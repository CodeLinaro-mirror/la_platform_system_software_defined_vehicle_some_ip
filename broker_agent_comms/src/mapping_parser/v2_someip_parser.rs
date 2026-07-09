// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use log::error;
use protobuf::EnumOrUnknown;
use std::collections::HashMap;
use std::str::FromStr;

use google_sdv_someip::aidl::google::sdv::someip::SomeIpService::SomeIpService;
use google_sdv_someip::aidl::google::sdv::someip::SomeIpServiceVersion::SomeIpServiceVersion;
use sdv_comms::sd::UnitType;
use someip_config::broker_params::SdMinorVersionMode;
use vsidl_v1::broker_config::SdMode;
use vsidl_v1::id_mapping::SomeIpToSdv;

use crate::agent::protocol_mapping::BrokerServiceUnit;
use crate::agent::protocol_mapping::GroupEventDefinition;
use crate::agent::protocol_mapping::GroupEventMapping;
use crate::agent::protocol_mapping::Metadata;
use crate::agent::protocol_mapping::ProtocolMapping;
use crate::agent::protocol_mapping::RpcMethodMappingInfo;
use crate::agent::protocol_mapping::SomeIpEventMappingInfo;
use crate::agent::protocol_mapping::SomeIpEventMappingType;
use crate::agent::protocol_mapping::SomeIpRpcMappingInfo;
use crate::agent::protocol_mapping::SomeIpServiceInstanceInfo;
use crate::agent::protocol_mapping::SomeIpServiceInstanceMapping;

pub(crate) struct V2SomeIpToSdvParser {
    default_sd_minor_version_mode: SdMinorVersionMode,
}

impl V2SomeIpToSdvParser {
    pub fn new(default_sd_minor_version_mode: SdMinorVersionMode) -> Self {
        Self { default_sd_minor_version_mode }
    }

    fn sd_mode_to_internal_enum(
        &self,
        sd_mode: Option<EnumOrUnknown<SdMode>>,
    ) -> SdMinorVersionMode {
        match sd_mode.and_then(|e| e.enum_value().ok()) {
            Some(SdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION) => {
                SdMinorVersionMode::ExactOrAnyMinorVersion
            }
            Some(SdMode::SD_MODE_MINIMUM_MINOR_VERSION) => SdMinorVersionMode::MinimumMinorVersion,
            _ => self.default_sd_minor_version_mode,
        }
    }

    pub fn process_someip_to_sdv(
        &self,
        mappings: &[SomeIpToSdv],
        protocol_mapping: &mut ProtocolMapping,
    ) {
        for mapping in mappings {
            let service_sd_minor_version_mode = self.sd_mode_to_internal_enum(mapping.sd_mode);
            let someip_service_instance_info = SomeIpServiceInstanceInfo::new(
                SomeIpService {
                    service_id: mapping.service_id as u16,
                    instance_id: mapping.instance_id as u16,
                    version: SomeIpServiceVersion {
                        major: mapping.major_version as i8,
                        minor: mapping.minor_version as i32,
                    },
                },
                service_sd_minor_version_mode,
            );

            let mut event_infos = Vec::new();
            for event_mapping in &mapping.event {
                let Some(source) = event_mapping.source.as_ref() else {
                    error!("Missing source in EventMapping for service {}", mapping.service_id);
                    continue;
                };
                let Some(publisher) = event_mapping.publisher.as_ref() else {
                    error!("Missing publisher in EventMapping for service {}", mapping.service_id);
                    continue;
                };

                let event_id = source.event_id as u16;
                let eventgroup_id = source.group_id as u16;

                let Ok(unit_type) = UnitType::from_str(&publisher.message) else {
                    error!(
                        "Failed to parse UnitType from message string {} in EventMapping",
                        publisher.message
                    );
                    continue;
                };

                let message_mapping =
                    publisher.message_mapping.as_ref().and_then(|s| match UnitType::from_str(s) {
                        Ok(ut) => Some(ut),
                        Err(e) => {
                            error!("Failed to parse message_mapping string {s}: {e}");
                            None
                        }
                    });

                let pub_metadata = Some(Metadata {
                    topic_name: publisher.topic.clone(),
                    capacity: publisher.capacity,
                });
                let service_unit_name =
                    publisher.service_unit_name.clone().unwrap_or_else(|| publisher.topic.clone());

                let broker_service_unit = BrokerServiceUnit {
                    service_unit_name,
                    pub_metadata,
                    unit_type,
                    message_mapping,
                };

                event_infos.push(SomeIpEventMappingInfo {
                    event_id,
                    eventgroup_id,
                    event_mapping_type: SomeIpEventMappingType::SIMPLE(Box::new(
                        broker_service_unit,
                    )),
                });
            }

            let mut rpc_infos = Vec::new();
            for rpc_mapping in &mapping.server {
                let Ok(unit_type) = UnitType::from_str(&rpc_mapping.service) else {
                    error!(
                        "Failed to parse UnitType from service string {} in RpcMapping",
                        rpc_mapping.service
                    );
                    continue;
                };

                let mut rpc_method_infos = Vec::new();
                for method in &rpc_mapping.method {
                    let service_arg_mapping =
                        method.service_arg_mapping.as_ref().and_then(
                            |s| match UnitType::from_str(s) {
                                Ok(ut) => Some(ut),
                                Err(e) => {
                                    error!("Failed to parse service_arg_mapping string {s}: {e}");
                                    None
                                }
                            },
                        );
                    let service_return_mapping = method.service_return_mapping.as_ref().and_then(
                        |s| match UnitType::from_str(s) {
                            Ok(ut) => Some(ut),
                            Err(e) => {
                                error!("Failed to parse service_return_mapping string {s}: {e}");
                                None
                            }
                        },
                    );

                    rpc_method_infos.push(RpcMethodMappingInfo {
                        sdv_method_name: method.name.clone(),
                        someip_method_id: method.id as u16,
                        service_arg_mapping,
                        service_return_mapping,
                        is_v2: true,
                    });
                }

                rpc_infos.push(SomeIpRpcMappingInfo {
                    broker_service_unit: BrokerServiceUnit {
                        service_unit_name: rpc_mapping.channel.clone(),
                        pub_metadata: None,
                        unit_type,
                        message_mapping: None,
                    },
                    rpc_method_infos,
                });
            }

            for split_event in &mapping.splittable_event {
                let Some(source) = split_event.source.as_ref() else {
                    error!("Missing source in SplittableEvent for service {}", mapping.service_id);
                    continue;
                };

                let event_id = source.event_id as u16;
                let eventgroup_id = source.group_id as u16;

                let Ok(event_unit_type) = UnitType::from_str(&split_event.event_message) else {
                    error!(
                        "Failed to parse UnitType from event_message string '{}' in SplittableEvent for service ID {}",
                        split_event.event_message, mapping.service_id
                    );
                    continue;
                };

                let mut service_unit_infos = Vec::new();
                for publisher in &split_event.publisher {
                    let Ok(unit_type) = UnitType::from_str(&publisher.message) else {
                        error!(
                            "Failed to parse UnitType from message string {} in SplittableEvent",
                            publisher.message
                        );
                        continue;
                    };
                    let message_mapping = publisher.message_mapping.as_ref().and_then(|s| {
                        match UnitType::from_str(s) {
                            Ok(ut) => Some(ut),
                            Err(e) => {
                                error!("Failed to parse message_mapping string {s}: {e}");
                                None
                            }
                        }
                    });
                    let pub_metadata = Some(Metadata {
                        topic_name: publisher.topic.clone(),
                        capacity: publisher.capacity,
                    });
                    let service_unit_name = publisher
                        .service_unit_name
                        .clone()
                        .unwrap_or_else(|| publisher.topic.clone());

                    let broker_service_unit = BrokerServiceUnit {
                        service_unit_name,
                        pub_metadata,
                        unit_type,
                        message_mapping,
                    };
                    service_unit_infos.push((broker_service_unit, HashMap::new()));
                }

                let group_event_mapping = GroupEventMapping {
                    group_event_definition: GroupEventDefinition::EventMessage(event_unit_type),
                    service_unit_infos,
                };

                event_infos.push(SomeIpEventMappingInfo {
                    event_id,
                    eventgroup_id,
                    event_mapping_type: SomeIpEventMappingType::GROUP(Box::new(
                        group_event_mapping,
                    )),
                });
            }

            if !event_infos.is_empty() || !rpc_infos.is_empty() {
                protocol_mapping.someip_service_instances.push(SomeIpServiceInstanceMapping {
                    someip_service_instance_info,
                    event_infos,
                    rpc_infos,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protobuf::MessageField;
    use vsidl_v1::id_mapping::MethodMapping;
    use vsidl_v1::id_mapping::some_ip_to_sdv::{
        EventMapping, EventSource, Publisher, RpcMapping, SplittableEvent,
    };

    #[test]
    fn test_process_someip_to_sdv_event_with_message_mapping() {
        let parser = V2SomeIpToSdvParser::new(SdMinorVersionMode::ExactOrAnyMinorVersion);
        let mut mapping = SomeIpToSdv::new();
        mapping.service_id = 100;
        mapping.instance_id = 1;
        mapping.major_version = 1;
        mapping.minor_version = 2;

        let mut event_mapping = EventMapping::new();
        let mut source = EventSource::new();
        source.group_id = 10;
        source.event_id = 20;
        event_mapping.source = MessageField::some(source);

        let mut publisher = Publisher::new();
        publisher.message = "com.test.pkg.Message".to_string();
        publisher.topic = "test/topic".to_string();
        publisher.capacity = 5;
        publisher.message_mapping = Some("com.test.pkg.MappedMessage".to_string());
        event_mapping.publisher = MessageField::some(publisher);

        mapping.event.push(event_mapping);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_someip_to_sdv(&[mapping], &mut protocol_mapping);

        assert_eq!(protocol_mapping.someip_service_instances.len(), 1);
        let inst = &protocol_mapping.someip_service_instances[0];
        assert_eq!(inst.someip_service_instance_info.someip_service_instance.service_id, 100);
        assert_eq!(inst.event_infos.len(), 1);

        if let SomeIpEventMappingType::SIMPLE(ref bsu) = inst.event_infos[0].event_mapping_type {
            assert_eq!(bsu.service_unit_name, "test/topic");
            assert_eq!(bsu.unit_type, UnitType::from_str("com.test.pkg.Message").unwrap());
            assert_eq!(
                bsu.message_mapping,
                Some(UnitType::from_str("com.test.pkg.MappedMessage").unwrap())
            );
        } else {
            panic!("Expected SIMPLE mapping");
        }
    }

    #[test]
    fn test_process_someip_to_sdv_rpc_with_arg_return_mapping() {
        let parser = V2SomeIpToSdvParser::new(SdMinorVersionMode::ExactOrAnyMinorVersion);
        let mut mapping = SomeIpToSdv::new();
        mapping.service_id = 200;
        mapping.instance_id = 2;
        mapping.major_version = 1;
        mapping.minor_version = 0;

        let mut rpc_mapping = RpcMapping::new();
        rpc_mapping.service = "com.test.pkg.Service".to_string();
        rpc_mapping.channel = "test/channel".to_string();

        let mut method = MethodMapping::new();
        method.id = 5;
        method.name = "TestMethod".to_string();
        method.service_arg_mapping = Some("com.test.pkg.ArgMapped".to_string());
        method.service_return_mapping = Some("com.test.pkg.ReturnMapped".to_string());
        rpc_mapping.method.push(method);

        mapping.server.push(rpc_mapping);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_someip_to_sdv(&[mapping], &mut protocol_mapping);

        assert_eq!(protocol_mapping.someip_service_instances.len(), 1);
        let inst = &protocol_mapping.someip_service_instances[0];
        assert_eq!(inst.rpc_infos.len(), 1);
        let rpc_info = &inst.rpc_infos[0];
        assert_eq!(rpc_info.rpc_method_infos.len(), 1);
        let m_info = &rpc_info.rpc_method_infos[0];
        assert_eq!(m_info.sdv_method_name, "TestMethod");
        assert_eq!(
            m_info.service_arg_mapping,
            Some(UnitType::from_str("com.test.pkg.ArgMapped").unwrap())
        );
        assert_eq!(
            m_info.service_return_mapping,
            Some(UnitType::from_str("com.test.pkg.ReturnMapped").unwrap())
        );
    }

    #[test]
    fn test_process_someip_to_sdv_splittable_event_with_event_message() {
        let parser = V2SomeIpToSdvParser::new(SdMinorVersionMode::ExactOrAnyMinorVersion);
        let mut mapping = SomeIpToSdv::new();
        mapping.service_id = 300;
        mapping.instance_id = 3;
        mapping.major_version = 1;
        mapping.minor_version = 0;

        let mut split_event = SplittableEvent::new();
        let mut source = EventSource::new();
        source.group_id = 50;
        source.event_id = 60;
        split_event.source = MessageField::some(source);
        split_event.event_message = "com.test.pkg.GroupEvent".to_string();

        let mut pub1 = Publisher::new();
        pub1.message = "com.test.pkg.Part1".to_string();
        pub1.topic = "test/part1".to_string();
        pub1.capacity = 10;
        pub1.message_mapping = Some("com.test.pkg.Part1Mapped".to_string());
        split_event.publisher.push(pub1);

        let mut pub2 = Publisher::new();
        pub2.message = "com.test.pkg.Part2".to_string();
        pub2.topic = "test/part2".to_string();
        pub2.capacity = 20;
        split_event.publisher.push(pub2);

        mapping.splittable_event.push(split_event);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_someip_to_sdv(&[mapping], &mut protocol_mapping);

        assert_eq!(protocol_mapping.someip_service_instances.len(), 1);
        let inst = &protocol_mapping.someip_service_instances[0];
        assert_eq!(inst.event_infos.len(), 1);
        let event_info = &inst.event_infos[0];
        assert_eq!(event_info.event_id, 60);
        assert_eq!(event_info.eventgroup_id, 50);

        if let SomeIpEventMappingType::GROUP(ref group_mapping) = event_info.event_mapping_type {
            assert_eq!(
                group_mapping.group_event_definition,
                GroupEventDefinition::EventMessage(
                    UnitType::from_str("com.test.pkg.GroupEvent").unwrap()
                )
            );
            assert_eq!(group_mapping.service_unit_infos.len(), 2);
            let (part1, _) = &group_mapping.service_unit_infos[0];
            assert_eq!(part1.service_unit_name, "test/part1");
            assert_eq!(part1.unit_type, UnitType::from_str("com.test.pkg.Part1").unwrap());
            assert_eq!(
                part1.message_mapping,
                Some(UnitType::from_str("com.test.pkg.Part1Mapped").unwrap())
            );

            let (part2, _) = &group_mapping.service_unit_infos[1];
            assert_eq!(part2.service_unit_name, "test/part2");
            assert_eq!(part2.unit_type, UnitType::from_str("com.test.pkg.Part2").unwrap());
            assert_eq!(part2.message_mapping, None);
        } else {
            panic!("Expected GROUP mapping");
        }
    }

    #[test]
    fn test_process_someip_to_sdv_splittable_event_invalid_event_message() {
        let parser = V2SomeIpToSdvParser::new(SdMinorVersionMode::ExactOrAnyMinorVersion);
        let mut mapping = SomeIpToSdv::new();
        mapping.service_id = 300;
        mapping.instance_id = 3;

        let mut split_event = SplittableEvent::new();
        let mut source = EventSource::new();
        source.group_id = 50;
        source.event_id = 60;
        split_event.source = MessageField::some(source);
        split_event.event_message = "invalid..unittype".to_string();

        let mut pub1 = Publisher::new();
        pub1.message = "com.test.pkg.Part1".to_string();
        pub1.topic = "test/part1".to_string();
        split_event.publisher.push(pub1);

        mapping.splittable_event.push(split_event);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_someip_to_sdv(&[mapping], &mut protocol_mapping);

        // SplittableEvent with invalid event_message should be skipped
        assert!(protocol_mapping.someip_service_instances.is_empty());
    }
}
