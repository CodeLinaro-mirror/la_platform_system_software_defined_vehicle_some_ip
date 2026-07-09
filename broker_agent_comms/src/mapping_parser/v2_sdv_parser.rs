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
use std::str::FromStr;

use google_sdv_someip::aidl::google::sdv::someip::SomeIpService::SomeIpService;
use google_sdv_someip::aidl::google::sdv::someip::SomeIpServiceVersion::SomeIpServiceVersion;
use sdv_comms::sd::UnitType;
use vsidl_v1::id_mapping::SdvToSomeIp;

use crate::agent::protocol_mapping::ProtocolMapping;
use crate::agent::protocol_mapping::RpcMethodMappingInfo;
use crate::agent::protocol_mapping::SdvIdentifier;
use crate::agent::protocol_mapping::SdvRpcMappingInfo;
use crate::agent::protocol_mapping::SdvServiceUnitInterface;
use crate::agent::protocol_mapping::SdvServiceUnitMapping;
use crate::agent::protocol_mapping::SdvTopicMappingInfo;
use crate::agent::protocol_mapping::SomeIpEvent;
use crate::agent::protocol_mapping::SomeIpMethod;

pub(crate) struct V2SdvToSomeIpParser;

impl V2SdvToSomeIpParser {
    pub fn new() -> Self {
        Self
    }

    pub fn process_sdv_to_someip(
        &self,
        mappings: &[SdvToSomeIp],
        protocol_mapping: &mut ProtocolMapping,
    ) {
        for mapping in mappings {
            for subscriber in &mapping.subscriber {
                let Ok(unit_type) = UnitType::from_str(&subscriber.message) else {
                    error!(
                        "Failed to parse UnitType from message string {} in TopicToSomeIpMapping",
                        subscriber.message
                    );
                    continue;
                };

                let message_mapping =
                    subscriber.message_mapping.as_ref().and_then(|s| match UnitType::from_str(s) {
                        Ok(ut) => Some(ut),
                        Err(e) => {
                            error!("Failed to parse message_mapping string {s}: {e}");
                            None
                        }
                    });

                let someip_event = subscriber.event.as_ref().map(|e| {
                    SomeIpEvent::new(
                        SomeIpService {
                            service_id: e.service_id as u16,
                            instance_id: e.instance_id as u16,
                            version: SomeIpServiceVersion {
                                major: e.major_version as i8,
                                minor: e.minor_version as i32,
                            },
                        },
                        e.event_id as u16,
                        e.group_id as u16,
                    )
                });

                let mut ff_methods = Vec::new();
                for ff in &subscriber.ff_trigger {
                    ff_methods.push(SomeIpMethod {
                        someip_service: SomeIpService {
                            service_id: ff.service_id as u16,
                            instance_id: ff.instance_id as u16,
                            version: SomeIpServiceVersion {
                                major: ff.major_version as i8,
                                minor: ff.minor_version as i32,
                            },
                        },
                        someip_method_id: ff.method_id as u16,
                    });
                }

                if subscriber.event.is_none() && ff_methods.is_empty() {
                    error!("One of subscriber.event or subscriber.ff_trigger must be set!");
                    continue;
                }

                let service_unit_interface = SdvServiceUnitInterface::TOPIC(SdvTopicMappingInfo {
                    someip_event,
                    ff_methods,
                    message_mapping: message_mapping.clone(),
                    is_v2: true,
                });

                protocol_mapping.sdv_service_units.push(SdvServiceUnitMapping {
                    sdv_identifier: SdvIdentifier::SoaInfo {
                        soa_identifier: subscriber.topic.clone(),
                    },
                    unit_type,
                    service_unit_interface,
                });
            }

            for client in &mapping.client {
                let Ok(unit_type) = UnitType::from_str(&client.service) else {
                    error!(
                        "Failed to parse UnitType from service string {} in ChannelToSomeIpMapping",
                        client.service
                    );
                    continue;
                };

                let Some(si) = client.service_instance.as_ref() else {
                    error!(
                        "Missing service_instance in ChannelToSomeIpMapping for {}",
                        client.channel
                    );
                    continue;
                };

                let someip_service_instance_info = SomeIpService {
                    service_id: si.service_id as u16,
                    instance_id: si.instance_id as u16,
                    version: SomeIpServiceVersion {
                        major: si.major_version as i8,
                        minor: si.minor_version as i32,
                    },
                };

                let mut rpc_method_infos = Vec::new();
                for method in &client.method {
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

                let service_unit_interface = SdvServiceUnitInterface::RPC(SdvRpcMappingInfo::new(
                    someip_service_instance_info,
                    rpc_method_infos,
                ));

                protocol_mapping.sdv_service_units.push(SdvServiceUnitMapping {
                    sdv_identifier: SdvIdentifier::SoaInfo {
                        soa_identifier: client.channel.clone(),
                    },
                    unit_type,
                    service_unit_interface,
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
    use vsidl_v1::id_mapping::sdv_to_some_ip::channel_to_some_ip_mapping::SomeIpServiceInstance;
    use vsidl_v1::id_mapping::sdv_to_some_ip::topic_to_some_ip_mapping::{
        FireAndForgetMethod, SomeIpEvent as ProtoSomeIpEvent,
    };
    use vsidl_v1::id_mapping::sdv_to_some_ip::{ChannelToSomeIpMapping, TopicToSomeIpMapping};

    #[test]
    fn test_process_sdv_to_someip_subscriber_combined() {
        let parser = V2SdvToSomeIpParser::new();
        let mut mapping = SdvToSomeIp::new();

        let mut topic_mapping = TopicToSomeIpMapping::new();
        topic_mapping.message = "com.test.pkg.TopicMsg".to_string();
        topic_mapping.topic = "test/sub/topic".to_string();
        topic_mapping.message_mapping = Some("com.test.pkg.TopicMsgMapped".to_string());

        let mut event = ProtoSomeIpEvent::new();
        event.service_id = 300;
        event.instance_id = 3;
        event.major_version = 1;
        event.minor_version = 0;
        event.group_id = 30;
        event.event_id = 40;
        topic_mapping.event = MessageField::some(event);

        let mut ff = FireAndForgetMethod::new();
        ff.service_id = 300;
        ff.instance_id = 3;
        ff.major_version = 1;
        ff.minor_version = 0;
        ff.method_id = 50;
        topic_mapping.ff_trigger.push(ff);

        mapping.subscriber.push(topic_mapping);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_sdv_to_someip(&[mapping], &mut protocol_mapping);

        assert_eq!(protocol_mapping.sdv_service_units.len(), 1);
        let su = &protocol_mapping.sdv_service_units[0];

        if let SdvServiceUnitInterface::TOPIC(ref tinfo) = su.service_unit_interface {
            assert_eq!(
                tinfo.someip_event,
                Some(SomeIpEvent::new(
                    SomeIpService {
                        service_id: 300,
                        instance_id: 3,
                        version: SomeIpServiceVersion { major: 1, minor: 0 },
                    },
                    40,
                    30,
                ))
            );
            assert_eq!(tinfo.ff_methods.len(), 1);
            assert_eq!(tinfo.ff_methods[0].someip_method_id, 50);
            assert_eq!(
                tinfo.message_mapping,
                Some(UnitType::from_str("com.test.pkg.TopicMsgMapped").unwrap())
            );
        } else {
            panic!("Expected TOPIC interface");
        }
    }

    #[test]
    fn test_process_sdv_to_someip_client() {
        let parser = V2SdvToSomeIpParser::new();
        let mut mapping = SdvToSomeIp::new();

        let mut channel_mapping = ChannelToSomeIpMapping::new();
        channel_mapping.service = "com.test.pkg.RpcService".to_string();
        channel_mapping.channel = "test/client/channel".to_string();

        let mut inst = SomeIpServiceInstance::new();
        inst.service_id = 400;
        inst.instance_id = 4;
        inst.major_version = 2;
        inst.minor_version = 1;
        channel_mapping.service_instance = MessageField::some(inst);

        let mut method = MethodMapping::new();
        method.id = 10;
        method.name = "ClientMethod".to_string();
        method.service_arg_mapping = Some("com.test.pkg.ClientArg".to_string());
        method.service_return_mapping = Some("com.test.pkg.ClientReturn".to_string());
        channel_mapping.method.push(method);

        mapping.client.push(channel_mapping);

        let mut protocol_mapping = ProtocolMapping::default();
        parser.process_sdv_to_someip(&[mapping], &mut protocol_mapping);

        assert_eq!(protocol_mapping.sdv_service_units.len(), 1);
        let su = &protocol_mapping.sdv_service_units[0];

        if let SdvServiceUnitInterface::RPC(ref rpc_mapping) = su.service_unit_interface {
            assert_eq!(rpc_mapping.someip_service.service_id, 400);
            let methods = &rpc_mapping.rpc_method_infos;
            assert_eq!(methods.len(), 1);
            assert_eq!(methods[0].sdv_method_name, "ClientMethod");
            assert_eq!(methods[0].someip_method_id, 10);
            assert_eq!(
                methods[0].service_arg_mapping,
                Some(UnitType::from_str("com.test.pkg.ClientArg").unwrap())
            );
            assert_eq!(
                methods[0].service_return_mapping,
                Some(UnitType::from_str("com.test.pkg.ClientReturn").unwrap())
            );
        } else {
            panic!("Expected RPC interface");
        }
    }
}
