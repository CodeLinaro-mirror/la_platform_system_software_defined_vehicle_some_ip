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

use anyhow::Context;
use anyhow::bail;
use protobuf::reflect::{FieldDescriptor, RuntimeFieldType, RuntimeType};
use protobuf::{descriptor::field_descriptor_proto::Type, reflect::MessageDescriptor};
use sdv_comms::id::ServiceFqin;
use sdv_config_provider::vsidl_provider_api::{PublicationDescriptor, VsidlConfigProvider};
use someip_config::serde_config::ffi::LenFieldSize;
use someip_serde_reflect::{
    SomeIpArrayTypeDefinition, SomeIpMessageTypeDefinition, SomeIpPrimitiveTypeDefinition,
    SomeIpStringTypeDefinition, SomeIpStructTypeDefinition,
};
use std::collections::HashSet;
use vsidl_v1::broker_config::LengthFieldSize;
use vsidl_v1::type_mapping::{NumericType, exts};

use crate::agent::protocol_mapping::SomeIpTypeMapping;
use crate::config::SomeIpTranslationDefaults;
use crate::translator::direct::incoming::primitive_metadata::PrimitiveTypeMetadata;
use crate::translator::direct::{
    SomeIpSizeType,
    incoming::{
        array_metadata::ArrayTypeMetadata,
        string_metadata::StringTypeMetadata,
        struct_metadata::{FieldMetadata, FieldTypeMetadata, StructTypeMetadata},
    },
};

#[derive(Debug)]
pub(crate) struct SomeIpPublicationMetadata {
    translation_metadata: StructTypeMetadata,
    sdv_publication_size: usize,
}

impl SomeIpPublicationMetadata {
    pub(crate) fn new(
        translation_metadata: StructTypeMetadata,
        sdv_publication_size: usize,
    ) -> SomeIpPublicationMetadata {
        SomeIpPublicationMetadata { translation_metadata, sdv_publication_size }
    }

    pub(crate) fn translation_metadata(&self) -> &StructTypeMetadata {
        &self.translation_metadata
    }

    pub(crate) fn sdv_publication_size(&self) -> usize {
        self.sdv_publication_size
    }

    pub(crate) fn builder() -> SomeIpPublicationMetadataBuilder {
        SomeIpPublicationMetadataBuilder
    }
}

pub(crate) struct SomeIpPublicationMetadataBuilder;

impl SomeIpPublicationMetadataBuilder {
    pub(crate) fn build_publication_metadata(
        &self,
        publication_descriptor: &PublicationDescriptor,
        someip_type_mapping: &SomeIpTypeMapping,
    ) -> anyhow::Result<SomeIpPublicationMetadata> {
        let publication_size = publication_descriptor.size_metadata.message_size as usize;
        match someip_type_mapping.type_mapping() {
            None => Ok(SomeIpPublicationMetadata::new(
                StructTypeMetadata::new(LenFieldSize::ZeroBytes, vec![]),
                publication_size,
            )),
            Some(someip_struct_type_definition) => {
                let metadata = SomeIpMetadataBuilder::build_struct_type_metadata(
                    &publication_descriptor.message_descriptor,
                    someip_struct_type_definition,
                )?;
                Ok(SomeIpPublicationMetadata::new(metadata, publication_size))
            }
        }
    }

    pub(crate) fn build_publication_metadata_from_someip_definition(
        &self,
        publication_descriptor: &PublicationDescriptor,
        someip_struct_type_definition: &SomeIpStructTypeDefinition,
    ) -> anyhow::Result<SomeIpPublicationMetadata> {
        let publication_size = publication_descriptor.size_metadata.message_size as usize;
        let translation_metadata = SomeIpMetadataBuilder::build_struct_type_metadata(
            &publication_descriptor.message_descriptor,
            someip_struct_type_definition,
        )?;
        Ok(SomeIpPublicationMetadata::new(translation_metadata, publication_size))
    }

    pub(crate) async fn build_publication_metadata_from_annotations(
        &self,
        publication_descriptor: &PublicationDescriptor,
        annotated_descriptor: &MessageDescriptor,
        config_provider: &dyn VsidlConfigProvider,
        broker_fqin: &ServiceFqin,
        defaults: &SomeIpTranslationDefaults,
    ) -> anyhow::Result<SomeIpPublicationMetadata> {
        let publication_size = publication_descriptor.size_metadata.message_size as usize;
        let translation_metadata =
            SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
                annotated_descriptor,
                config_provider,
                broker_fqin,
                defaults,
            )
            .await?;
        Ok(SomeIpPublicationMetadata::new(translation_metadata, publication_size))
    }
}

#[derive(Debug)]
pub(crate) struct SomeIpRpcMetadata {
    translation_metadata: StructTypeMetadata,
}

impl SomeIpRpcMetadata {
    pub(crate) fn get_translation_metadata(&self) -> &StructTypeMetadata {
        &self.translation_metadata
    }
}

pub(crate) struct SomeIpMetadataBuilder;

impl SomeIpMetadataBuilder {
    pub(crate) fn build_rpc_metadata(
        message_descriptor: Option<&MessageDescriptor>,
        someip_struct_type_definition: Option<&SomeIpStructTypeDefinition>,
    ) -> anyhow::Result<SomeIpRpcMetadata> {
        match (message_descriptor, someip_struct_type_definition) {
            (Some(descriptor), Some(mapping)) => Ok(SomeIpRpcMetadata {
                translation_metadata: Self::build_struct_type_metadata(descriptor, mapping)?,
            }),
            (None, None) => Ok(SomeIpRpcMetadata {
                translation_metadata: StructTypeMetadata {
                    someip_len_field_size: LenFieldSize::ZeroBytes,
                    fields: Vec::new(),
                },
            }),
            (None, Some(_)) => {
                Err(anyhow::anyhow!("Missing SOME/IP type definition for SOME/IP method."))
            }
            (Some(_), None) => {
                Err(anyhow::anyhow!("Missing SOME/IP method descriptor for SOME/IP method."))
            }
        }
    }

    pub(crate) async fn build_rpc_metadata_from_annotations(
        message_descriptor: Option<&MessageDescriptor>,
        annotated_descriptor: Option<&MessageDescriptor>,
        config_provider: &dyn VsidlConfigProvider,
        broker_fqin: &ServiceFqin,
        defaults: &SomeIpTranslationDefaults,
    ) -> anyhow::Result<SomeIpRpcMetadata> {
        match (message_descriptor, annotated_descriptor) {
            (Some(_), Some(annotated)) => Ok(SomeIpRpcMetadata {
                translation_metadata: Self::build_struct_type_metadata_from_annotations(
                    annotated,
                    config_provider,
                    broker_fqin,
                    defaults,
                )
                .await?,
            }),
            (None, None) => Ok(SomeIpRpcMetadata {
                translation_metadata: StructTypeMetadata {
                    someip_len_field_size: LenFieldSize::ZeroBytes,
                    fields: Vec::new(),
                },
            }),
            (None, Some(_)) => {
                Err(anyhow::anyhow!("Missing message descriptor for SOME/IP RPC method."))
            }
            (Some(_), None) => {
                Err(anyhow::anyhow!("Missing annotated descriptor for SOME/IP RPC method."))
            }
        }
    }

    fn build_struct_type_metadata(
        message_descriptor: &MessageDescriptor,
        someip_struct_type_definition: &SomeIpStructTypeDefinition,
    ) -> anyhow::Result<StructTypeMetadata> {
        let mut fields = Vec::new();
        if someip_struct_type_definition.length_field_size != LenFieldSize::ZeroBytes
            && someip_struct_type_definition.length_field_size != LenFieldSize::OneByte
            && someip_struct_type_definition.length_field_size != LenFieldSize::TwoBytes
            && someip_struct_type_definition.length_field_size != LenFieldSize::FourBytes
        {
            bail!(
                "Invalid length field size for struct size type: {:?}, proto message name: \"{}\"",
                someip_struct_type_definition.length_field_size,
                message_descriptor.full_name()
            )
        }

        for field in &someip_struct_type_definition.fields {
            let Some(field_descriptor) = message_descriptor.field_by_name(&field.field_name) else {
                bail!(
                    "Could not find protobuf field with name \"{}\" in proto message \"{}\"",
                    field.field_name,
                    message_descriptor.full_name()
                )
            };
            let field_number = field_descriptor.number() as u32;
            let is_repeated = field_descriptor.is_repeated();
            let protobuf_field_type = field_descriptor.proto().type_();
            match field.field_type {
                SomeIpMessageTypeDefinition::PRIMITIVE(primitive_type_def) => {
                    if is_repeated {
                        bail!(
                            "Cannot map a SOME/IP primitive type to a repeated field. Field name: \"{}\", proto message name: {}",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    }
                    let primitive_type_metadata = Self::build_primitive_type_metadata(
                        primitive_type_def,
                        protobuf_field_type,
                    )
                    .with_context(|| {
                        format!(
                            "Error parsing field with name: \"{}\", in proto message: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    })?;

                    let field_metadata = FieldMetadata::new(
                        field_number,
                        FieldTypeMetadata::Primitive(primitive_type_metadata),
                    );
                    fields.push(field_metadata);
                }
                SomeIpMessageTypeDefinition::STRING(ref string_type_def) => {
                    if is_repeated {
                        bail!(
                            "Cannot map a SOME/IP string type to a repeated field. Field name: \"{}\", proto message name: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    }
                    let string_type_metadata = Self::build_string_type_metadata(
                        string_type_def,
                        protobuf_field_type,
                    )
                    .with_context(|| {
                        format!(
                            "Error parsing field with name: \"{}\", in proto message: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    })?;

                    let field_metadata = FieldMetadata::new(
                        field_number,
                        FieldTypeMetadata::String(string_type_metadata),
                    );
                    fields.push(field_metadata);
                }
                SomeIpMessageTypeDefinition::ARRAY(ref array_type_def) => {
                    let array_type_metadata = Self::build_array_type_metadata(
                        array_type_def,
                        protobuf_field_type,
                        &field_descriptor,
                        is_repeated,
                    )
                    .with_context(|| {
                        format!(
                            "Error parsing field with name: \"{}\", in proto message: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    })?;

                    let field_metadata = FieldMetadata::new(
                        field_number,
                        FieldTypeMetadata::Array(array_type_metadata),
                    );
                    fields.push(field_metadata);
                }
                SomeIpMessageTypeDefinition::STRUCT(ref struct_type_def) => {
                    if is_repeated {
                        bail!(
                            "Cannot map a SOME/IP struct type to a repeated field. Field name: \"{}\", proto message name: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    }
                    let RuntimeType::Message(message_descriptor) =
                        field_descriptor.singular_runtime_type()
                    else {
                        bail!(
                            "SOME/IP structs can only map to protobuf messages. Field name: \"{}\", proto message name: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    };
                    let struct_field_type = Self::build_struct_type_metadata(
                        &message_descriptor,
                        struct_type_def,
                    )
                    .with_context(|| {
                        format!(
                            "Error parsing field with name: \"{}\", in proto message: \"{}\"",
                            field.field_name,
                            message_descriptor.full_name()
                        )
                    })?;

                    let field_metadata = FieldMetadata::new(
                        field_number,
                        FieldTypeMetadata::Struct(struct_field_type),
                    );
                    fields.push(field_metadata);
                }
            }
        }
        Ok(StructTypeMetadata::new(someip_struct_type_definition.length_field_size, fields))
    }

    fn build_primitive_type_metadata(
        primitive_type_def: SomeIpPrimitiveTypeDefinition,
        protobuf_field_type: Type,
    ) -> anyhow::Result<PrimitiveTypeMetadata> {
        if Self::is_not_primitive_protobuf_type(protobuf_field_type) {
            bail!("Expected a primitive protobuf type, found {:?}", protobuf_field_type);
        }
        PrimitiveTypeMetadata::new(primitive_type_def, protobuf_field_type)
    }

    fn build_string_type_metadata(
        string_type_definition: &SomeIpStringTypeDefinition,
        protobuf_field_type: Type,
    ) -> anyhow::Result<StringTypeMetadata> {
        if protobuf_field_type != Type::TYPE_STRING {
            bail!("Expected a string protobuf type, found {:?}", protobuf_field_type);
        }
        let someip_size_type = SomeIpSizeType::new(
            string_type_definition.fixed_length,
            string_type_definition.length_field_size,
        )?;
        Ok(StringTypeMetadata::new(someip_size_type))
    }

    fn build_array_type_metadata(
        array_type_definition: &SomeIpArrayTypeDefinition,
        protobuf_field_type: Type,
        field_descriptor: &FieldDescriptor,
        is_repeated: bool,
    ) -> anyhow::Result<ArrayTypeMetadata> {
        let size_type = SomeIpSizeType::new(
            array_type_definition.fixed_length,
            array_type_definition.length_field_size,
        )?;

        if !is_repeated {
            if protobuf_field_type != Type::TYPE_BYTES {
                bail!(
                    "SOME/IP array types can only be mapped to repeated fields or to bytes fields - found {:?} for field {:?}",
                    protobuf_field_type,
                    field_descriptor.name()
                )
            }
            if SomeIpMessageTypeDefinition::PRIMITIVE(SomeIpPrimitiveTypeDefinition::U8)
                != *array_type_definition.array_type
            {
                bail!(
                    "Only an array of SOME/IP u8 can map to a protobuf bytes field, found {:?} for field {:?}",
                    array_type_definition.array_type,
                    field_descriptor.name()
                )
            }
            Ok(ArrayTypeMetadata::new_bytes(size_type))
        } else {
            match *array_type_definition.array_type {
                SomeIpMessageTypeDefinition::PRIMITIVE(some_ip_primitive_type_definition) => {
                    ArrayTypeMetadata::new_primitive(
                        size_type,
                        some_ip_primitive_type_definition,
                        protobuf_field_type,
                    )
                }
                SomeIpMessageTypeDefinition::STRING(ref some_ip_string_type_definition) => {
                    let string_type_metadata = Self::build_string_type_metadata(
                        some_ip_string_type_definition,
                        protobuf_field_type,
                    )?;
                    Ok(ArrayTypeMetadata::new_string(size_type, string_type_metadata))
                }
                SomeIpMessageTypeDefinition::ARRAY(ref some_ip_array_type_definition) => {
                    // this can only be a repeated bytes field
                    if protobuf_field_type != Type::TYPE_BYTES {
                        bail!(
                            "SOME/IP 2d arrays can only be mapped to a repeated bytes field - found {:?} for field {:?}",
                            protobuf_field_type,
                            field_descriptor.name()
                        )
                    }
                    if SomeIpMessageTypeDefinition::PRIMITIVE(SomeIpPrimitiveTypeDefinition::U8)
                        != *some_ip_array_type_definition.array_type
                    {
                        bail!(
                            "Only a 2d array of SOME/IP u8 can map to a repeated bytes field - found {:?} for field {:?}",
                            some_ip_array_type_definition.array_type,
                            field_descriptor.name()
                        )
                    }
                    let nested_size_type = SomeIpSizeType::new(
                        some_ip_array_type_definition.fixed_length,
                        some_ip_array_type_definition.length_field_size,
                    )?;
                    Ok(ArrayTypeMetadata::new_repeated_bytes(size_type, nested_size_type))
                }
                SomeIpMessageTypeDefinition::STRUCT(ref some_ip_struct_type_definition) => {
                    let RuntimeFieldType::Repeated(RuntimeType::Message(message_descriptor)) =
                        field_descriptor.runtime_field_type()
                    else {
                        bail!(
                            "SOME/IP structs can only map to protobuf messages - found {} for field {:?}",
                            field_descriptor,
                            field_descriptor.name()
                        )
                    };
                    let struct_type = Self::build_struct_type_metadata(
                        &message_descriptor,
                        some_ip_struct_type_definition,
                    )?;
                    Ok(ArrayTypeMetadata::new_struct(size_type, struct_type))
                }
            }
        }
    }

    fn is_not_primitive_protobuf_type(protobuf_field_type: Type) -> bool {
        protobuf_field_type == Type::TYPE_STRING
            || protobuf_field_type == Type::TYPE_BYTES
            || protobuf_field_type == Type::TYPE_MESSAGE
            || protobuf_field_type == Type::TYPE_GROUP
    }

    pub(crate) fn map_length_field_size(
        length_field_size: Option<LengthFieldSize>,
    ) -> LenFieldSize {
        match length_field_size {
            Some(LengthFieldSize::FIELD_SIZE_ZERO_BYTES) => LenFieldSize::ZeroBytes,
            Some(LengthFieldSize::FIELD_SIZE_ONE_BYTE) => LenFieldSize::OneByte,
            Some(LengthFieldSize::FIELD_SIZE_TWO_BYTES) => LenFieldSize::TwoBytes,
            Some(LengthFieldSize::FIELD_SIZE_FOUR_BYTES) => LenFieldSize::FourBytes,
            _ => LenFieldSize::ZeroBytes,
        }
    }

    pub(crate) fn map_numeric_type(
        numeric_type: NumericType,
    ) -> anyhow::Result<SomeIpPrimitiveTypeDefinition> {
        match numeric_type {
            NumericType::NUMERIC_INT8 => Ok(SomeIpPrimitiveTypeDefinition::I8),
            NumericType::NUMERIC_INT16 => Ok(SomeIpPrimitiveTypeDefinition::I16),
            NumericType::NUMERIC_INT32 => Ok(SomeIpPrimitiveTypeDefinition::I32),
            NumericType::NUMERIC_INT64 => Ok(SomeIpPrimitiveTypeDefinition::I64),
            NumericType::NUMERIC_UINT8 => Ok(SomeIpPrimitiveTypeDefinition::U8),
            NumericType::NUMERIC_UINT16 => Ok(SomeIpPrimitiveTypeDefinition::U16),
            NumericType::NUMERIC_UINT32 => Ok(SomeIpPrimitiveTypeDefinition::U32),
            NumericType::NUMERIC_UINT64 => Ok(SomeIpPrimitiveTypeDefinition::U64),
            NumericType::NUMERIC_FLOAT32 => Ok(SomeIpPrimitiveTypeDefinition::F32),
            NumericType::NUMERIC_FLOAT64 => Ok(SomeIpPrimitiveTypeDefinition::F64),
            _ => bail!("Unknown numeric type specified"),
        }
    }

    pub(crate) fn map_default_primitive_type(
        protobuf_field_type: Type,
    ) -> anyhow::Result<SomeIpPrimitiveTypeDefinition> {
        match protobuf_field_type {
            Type::TYPE_INT32 | Type::TYPE_SINT32 | Type::TYPE_SFIXED32 => {
                Ok(SomeIpPrimitiveTypeDefinition::I32)
            }
            Type::TYPE_INT64 | Type::TYPE_SINT64 | Type::TYPE_SFIXED64 => {
                Ok(SomeIpPrimitiveTypeDefinition::I64)
            }
            Type::TYPE_UINT32 | Type::TYPE_FIXED32 => Ok(SomeIpPrimitiveTypeDefinition::U32),
            Type::TYPE_UINT64 | Type::TYPE_FIXED64 => Ok(SomeIpPrimitiveTypeDefinition::U64),
            Type::TYPE_FLOAT => Ok(SomeIpPrimitiveTypeDefinition::F32),
            Type::TYPE_DOUBLE => Ok(SomeIpPrimitiveTypeDefinition::F64),
            Type::TYPE_BOOL => Ok(SomeIpPrimitiveTypeDefinition::BOOLEAN),
            Type::TYPE_ENUM => Ok(SomeIpPrimitiveTypeDefinition::I32),
            proto_type => bail!("Trying to map non-primitive protobuf type {proto_type:?}"),
        }
    }

    pub(crate) fn build_array_size_type_from_annotations(
        annotated_field: &FieldDescriptor,
        default_len_field_size: LenFieldSize,
    ) -> anyhow::Result<SomeIpSizeType> {
        let field_options = &annotated_field.proto().options;
        let array_config = exts::array_config.get(field_options);
        if let Some(ref config) = array_config {
            if config.has_fixed_size() {
                SomeIpSizeType::new(Some(config.fixed_size() as usize), LenFieldSize::ZeroBytes)
            } else if config.has_len_field_size() {
                let len_field = Self::map_length_field_size(Some(config.len_field_size()));
                SomeIpSizeType::new(None, len_field)
            } else {
                SomeIpSizeType::new(None, default_len_field_size)
            }
        } else {
            SomeIpSizeType::new(None, default_len_field_size)
        }
    }

    pub(crate) fn build_string_size_type_from_annotations(
        annotated_field: &FieldDescriptor,
        default_len_field_size: LenFieldSize,
    ) -> anyhow::Result<SomeIpSizeType> {
        let field_options = &annotated_field.proto().options;
        let string_config = exts::string_config.get(field_options);
        if let Some(ref config) = string_config {
            if config.has_fixed_size() {
                SomeIpSizeType::new(Some(config.fixed_size() as usize), LenFieldSize::ZeroBytes)
            } else if config.has_len_field_size() {
                let len_field = Self::map_length_field_size(Some(config.len_field_size()));
                SomeIpSizeType::new(None, len_field)
            } else {
                SomeIpSizeType::new(None, default_len_field_size)
            }
        } else {
            SomeIpSizeType::new(None, default_len_field_size)
        }
    }

    pub(crate) fn map_primitive_type_from_annotations(
        annotated_field: &FieldDescriptor,
    ) -> anyhow::Result<SomeIpPrimitiveTypeDefinition> {
        let protobuf_field_type = annotated_field.proto().type_();
        if Self::is_not_primitive_protobuf_type(protobuf_field_type) {
            bail!("Expected a primitive protobuf type, found {:?}", protobuf_field_type);
        }

        let field_options = &annotated_field.proto().options;
        if let Some(num_type) =
            exts::numeric_type.get(field_options).and_then(|e| e.enum_value().ok())
        {
            Self::map_numeric_type(num_type)
        } else {
            Self::map_default_primitive_type(protobuf_field_type)
        }
    }

    pub(crate) async fn build_field_type_metadata_from_annotations(
        annotated_field: &FieldDescriptor,
        config_provider: &dyn VsidlConfigProvider,
        broker_fqin: &ServiceFqin,
        defaults: &SomeIpTranslationDefaults,
    ) -> anyhow::Result<FieldTypeMetadata> {
        let field_options = &annotated_field.proto().options;
        let is_repeated = annotated_field.is_repeated();
        let protobuf_field_type = annotated_field.proto().type_();

        if is_repeated || protobuf_field_type == Type::TYPE_BYTES {
            let array_meta = Self::build_array_type_metadata_from_annotations(
                annotated_field,
                config_provider,
                broker_fqin,
                defaults,
            )
            .await?;
            Ok(FieldTypeMetadata::Array(array_meta))
        } else if protobuf_field_type == Type::TYPE_MESSAGE {
            let RuntimeType::Message(nested_annotated_msg) =
                annotated_field.singular_runtime_type()
            else {
                bail!(
                    "SOME/IP structs can only map to protobuf messages. Field name: \"{}\"",
                    annotated_field.name()
                );
            };
            let struct_config = exts::struct_config.get(field_options);
            let nested_msg = if let Some(mapped_name) = struct_config
                .as_ref()
                .and_then(|c| c.message_mapping.as_deref())
                .filter(|s| !s.is_empty())
            {
                config_provider
                    .get_message_descriptor(broker_fqin, mapped_name)
                    .await
                    .with_context(|| {
                        format!(
                            "Unable to fetch message descriptor for mapped message \"{}\"",
                            mapped_name
                        )
                    })?
            } else {
                nested_annotated_msg
            };
            let nested_struct = Box::pin(Self::build_struct_type_metadata_from_annotations(
                &nested_msg,
                config_provider,
                broker_fqin,
                defaults,
            ))
            .await?;
            Ok(FieldTypeMetadata::Struct(nested_struct))
        } else if protobuf_field_type == Type::TYPE_STRING {
            let string_meta = Self::build_string_type_metadata_from_annotations(
                annotated_field,
                defaults.string_length_field_size,
            )?;
            Ok(FieldTypeMetadata::String(string_meta))
        } else {
            let primitive_meta =
                Self::build_primitive_type_metadata_from_annotations(annotated_field)?;
            Ok(FieldTypeMetadata::Primitive(primitive_meta))
        }
    }

    pub(crate) async fn build_struct_type_metadata_from_annotations(
        annotated_descriptor: &MessageDescriptor,
        config_provider: &dyn VsidlConfigProvider,
        broker_fqin: &ServiceFqin,
        defaults: &SomeIpTranslationDefaults,
    ) -> anyhow::Result<StructTypeMetadata> {
        let message_config = exts::message_config.get(&annotated_descriptor.proto().options);

        let struct_len_field_size = message_config
            .as_ref()
            .and_then(|config| config.len_field_size.as_ref())
            .and_then(|size| size.enum_value().ok())
            .map(|size| Self::map_length_field_size(Some(size)))
            .unwrap_or(defaults.struct_length_field_size);

        let mut field_descriptors: Vec<FieldDescriptor> = annotated_descriptor.fields().collect();
        field_descriptors.sort_by_key(|f| f.number());

        if let Some(ref config) = message_config {
            if !config.field_numbers.is_empty() {
                let mut ordered_fields = Vec::new();
                let mut seen_fields = HashSet::new();
                for &field_num in &config.field_numbers {
                    if seen_fields.contains(&field_num) {
                        bail!(
                            "Field number {} specified multiple times in message_config for message {}",
                            field_num,
                            annotated_descriptor.full_name()
                        )
                    }
                    seen_fields.insert(field_num);
                    if let Some(field_desc) = annotated_descriptor.field_by_number(field_num) {
                        ordered_fields.push(field_desc);
                    } else {
                        bail!(
                            "Field number {} specified in message_config not found in message \"{}\"",
                            field_num,
                            annotated_descriptor.full_name()
                        );
                    }
                }
                field_descriptors = ordered_fields;
            }
        }

        let mut fields = Vec::new();
        for annotated_field in field_descriptors {
            let field_options = &annotated_field.proto().options;
            let field_number = annotated_field.number() as u32;

            let field_type_metadata = Self::build_field_type_metadata_from_annotations(
                &annotated_field,
                config_provider,
                broker_fqin,
                defaults,
            )
            .await
            .with_context(|| {
                format!(
                    "Error parsing field with name: \"{}\", in proto message: \"{}\"",
                    annotated_field.name(),
                    annotated_descriptor.full_name()
                )
            })?;

            let skip_translation = exts::skip_translation.get(field_options).unwrap_or(false);
            fields.push(FieldMetadata::new_with_skip(
                field_number,
                field_type_metadata,
                skip_translation,
            ));
        }

        Ok(StructTypeMetadata::new(struct_len_field_size, fields))
    }

    async fn build_array_type_metadata_from_annotations(
        annotated_field: &FieldDescriptor,
        config_provider: &dyn VsidlConfigProvider,
        broker_fqin: &ServiceFqin,
        defaults: &SomeIpTranslationDefaults,
    ) -> anyhow::Result<ArrayTypeMetadata> {
        let size_type = Self::build_array_size_type_from_annotations(
            annotated_field,
            defaults.array_length_field_size,
        )?;

        let is_repeated = annotated_field.is_repeated();
        let protobuf_field_type = annotated_field.proto().type_();

        if !is_repeated {
            if protobuf_field_type != Type::TYPE_BYTES {
                bail!(
                    "SOME/IP array types can only be mapped to repeated fields or to bytes fields - found {:?} for field {:?}",
                    protobuf_field_type,
                    annotated_field.name()
                );
            }
            return Ok(ArrayTypeMetadata::new_bytes(size_type));
        }

        match annotated_field.runtime_field_type() {
            RuntimeFieldType::Repeated(RuntimeType::Message(nested_annotated_msg)) => {
                let field_options = &annotated_field.proto().options;
                let struct_config = exts::struct_config.get(field_options);
                let nested_msg = if let Some(mapped_name) = struct_config
                    .as_ref()
                    .and_then(|c| c.message_mapping.as_deref())
                    .filter(|s| !s.is_empty())
                {
                    config_provider
                        .get_message_descriptor(broker_fqin, mapped_name)
                        .await
                        .with_context(|| {
                            format!(
                                "Unable to fetch message descriptor for mapped message \"{}\"",
                                mapped_name
                            )
                        })?
                } else {
                    nested_annotated_msg
                };
                let nested_struct = Box::pin(Self::build_struct_type_metadata_from_annotations(
                    &nested_msg,
                    config_provider,
                    broker_fqin,
                    defaults,
                ))
                .await?;
                Ok(ArrayTypeMetadata::new_struct(size_type, nested_struct))
            }
            RuntimeFieldType::Repeated(RuntimeType::String) => {
                let string_meta = Self::build_string_type_metadata_from_annotations(
                    annotated_field,
                    defaults.string_length_field_size,
                )?;
                Ok(ArrayTypeMetadata::new_string(size_type, string_meta))
            }
            RuntimeFieldType::Repeated(RuntimeType::VecU8) => {
                // TODO(b/552891853): Change when we have a dedicated bytes_config
                Ok(ArrayTypeMetadata::new_repeated_bytes(size_type, size_type))
            }
            _ => {
                let primitive_type = Self::map_primitive_type_from_annotations(annotated_field)?;
                ArrayTypeMetadata::new_primitive(size_type, primitive_type, protobuf_field_type)
            }
        }
    }

    fn build_string_type_metadata_from_annotations(
        annotated_field: &FieldDescriptor,
        default_len_field_size: LenFieldSize,
    ) -> anyhow::Result<StringTypeMetadata> {
        let protobuf_field_type = annotated_field.proto().type_();
        if protobuf_field_type != Type::TYPE_STRING {
            bail!("Expected a string protobuf type, found {:?}", protobuf_field_type);
        }

        let size_type =
            Self::build_string_size_type_from_annotations(annotated_field, default_len_field_size)?;
        Ok(StringTypeMetadata::new(size_type))
    }

    fn build_primitive_type_metadata_from_annotations(
        annotated_field: &FieldDescriptor,
    ) -> anyhow::Result<PrimitiveTypeMetadata> {
        let protobuf_field_type = annotated_field.proto().type_();
        let primitive_type = Self::map_primitive_type_from_annotations(annotated_field)?;
        PrimitiveTypeMetadata::new(primitive_type, protobuf_field_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translator::direct::incoming::array_metadata::ArrayType;
    use protobuf::Message;
    use protobuf::descriptor::{
        DescriptorProto, FieldDescriptorProto, FileDescriptorProto, field_descriptor_proto::Label,
    };
    use protobuf::reflect::FileDescriptor;
    use sdv_config_provider::vsidl_provider_api::{MockVsidlConfigProvider, SizeMetadata};
    use someip_config::serde_config::ffi::StringType;
    use someip_serde_reflect::SomeIpStructFieldTypeDefinition;

    fn make_field(
        name: &str,
        number: i32,
        type_: Type,
        label: Label,
        type_name: Option<&str>,
    ) -> FieldDescriptorProto {
        let mut field = FieldDescriptorProto::new();
        field.set_name(name.to_string());
        field.set_number(number);
        field.set_type(type_);
        field.set_label(label);
        if let Some(tn) = type_name {
            field.set_type_name(tn.to_string());
        }
        field
    }

    fn test_broker_fqin() -> ServiceFqin {
        ServiceFqin::builder()
            .sdv_vm_name("instance1")
            .sdv_package_name("test.package")
            .service_bundle_name("TestBundle")
            .service_instance_name("num1")
            .build()
            .unwrap()
    }

    fn file_descriptor_for_test() -> FileDescriptorProto {
        let mut simple_msg = DescriptorProto::new();
        simple_msg.set_name("Simple".to_string());
        simple_msg.field.push(make_field("val", 1, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None));

        let mut complex_msg = DescriptorProto::new();
        complex_msg.set_name("Complex".to_string());
        complex_msg.field.push(make_field(
            "primitive_field",
            1,
            Type::TYPE_UINT32,
            Label::LABEL_OPTIONAL,
            None,
        ));
        complex_msg.field.push(make_field(
            "string_field",
            2,
            Type::TYPE_STRING,
            Label::LABEL_OPTIONAL,
            None,
        ));
        complex_msg.field.push(make_field(
            "bytes_field",
            3,
            Type::TYPE_BYTES,
            Label::LABEL_OPTIONAL,
            None,
        ));
        complex_msg.field.push(make_field(
            "repeated_primitive_field",
            4,
            Type::TYPE_UINT32,
            Label::LABEL_REPEATED,
            None,
        ));
        complex_msg.field.push(make_field(
            "repeated_string_field",
            5,
            Type::TYPE_STRING,
            Label::LABEL_REPEATED,
            None,
        ));
        complex_msg.field.push(make_field(
            "repeated_bytes_field",
            6,
            Type::TYPE_BYTES,
            Label::LABEL_REPEATED,
            None,
        ));
        complex_msg.field.push(make_field(
            "struct_field",
            7,
            Type::TYPE_MESSAGE,
            Label::LABEL_OPTIONAL,
            Some(".test.Simple"),
        ));
        complex_msg.field.push(make_field(
            "repeated_struct_field",
            8,
            Type::TYPE_MESSAGE,
            Label::LABEL_REPEATED,
            Some(".test.Simple"),
        ));

        let mut file_descriptor = FileDescriptorProto::new();
        file_descriptor.set_name("test.proto".to_string());
        file_descriptor.set_package("test".to_string());
        file_descriptor.message_type.push(simple_msg);
        file_descriptor.message_type.push(complex_msg);
        file_descriptor
    }

    fn get_message_descriptor(
        file_descriptor_proto: &FileDescriptorProto,
        message_name: &str,
    ) -> MessageDescriptor {
        let file_descriptor = FileDescriptor::new_dynamic(file_descriptor_proto.clone(), &[])
            .expect("Failed to create FileDescriptor");
        file_descriptor.message_by_package_relative_name(message_name).unwrap()
    }

    #[test]
    fn test_is_not_primitive_protobuf_type() {
        assert!(SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_STRING));
        assert!(SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_BYTES));
        assert!(SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_MESSAGE));
        assert!(SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_GROUP));
        assert!(!SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_UINT32));
        assert!(!SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_BOOL));
        assert!(!SomeIpMetadataBuilder::is_not_primitive_protobuf_type(Type::TYPE_FLOAT));
    }

    #[test]
    fn test_build_primitive_type_metadata_success() {
        let result = SomeIpMetadataBuilder::build_primitive_type_metadata(
            SomeIpPrimitiveTypeDefinition::U32,
            Type::TYPE_UINT32,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_primitive_type_metadata_not_primitive_proto() {
        let result = SomeIpMetadataBuilder::build_primitive_type_metadata(
            SomeIpPrimitiveTypeDefinition::U32,
            Type::TYPE_STRING,
        );
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Expected a primitive protobuf type, found TYPE_STRING"
        );
    }

    #[test]
    fn test_build_primitive_type_metadata_invalid_mapping() {
        let result = SomeIpMetadataBuilder::build_primitive_type_metadata(
            SomeIpPrimitiveTypeDefinition::U32,
            Type::TYPE_BOOL,
        );
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Type mismatch: SOME/IP type U32 cannot be mapped to proto type TYPE_BOOL"
        );
    }

    #[test]
    fn test_build_string_type_metadata_success_variable() {
        let someip_def = SomeIpStringTypeDefinition {
            fixed_length: None,
            bom: StringType::UTF_8,
            length_field_size: LenFieldSize::TwoBytes,
        };
        let result =
            SomeIpMetadataBuilder::build_string_type_metadata(&someip_def, Type::TYPE_STRING)
                .unwrap();
        assert_eq!(
            result,
            StringTypeMetadata::new(SomeIpSizeType::VARIABLE(LenFieldSize::TwoBytes))
        );
    }

    #[test]
    fn test_build_string_type_metadata_success_fixed() {
        let someip_def = SomeIpStringTypeDefinition {
            fixed_length: Some(10),
            bom: StringType::UTF_8,
            length_field_size: LenFieldSize::ZeroBytes, // ignored
        };
        let result =
            SomeIpMetadataBuilder::build_string_type_metadata(&someip_def, Type::TYPE_STRING)
                .unwrap();
        assert_eq!(result, StringTypeMetadata::new(SomeIpSizeType::FIXED(10)));
    }

    #[test]
    fn test_build_string_type_metadata_not_string_proto() {
        let someip_def = SomeIpStringTypeDefinition {
            fixed_length: None,
            bom: StringType::UTF_8,
            length_field_size: LenFieldSize::TwoBytes,
        };
        let result =
            SomeIpMetadataBuilder::build_string_type_metadata(&someip_def, Type::TYPE_UINT32);
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Expected a string protobuf type, found TYPE_UINT32"
        );
    }

    #[test]
    fn test_build_string_type_metadata_invalid_size_type() {
        let someip_def = SomeIpStringTypeDefinition {
            fixed_length: None,
            bom: StringType::UTF_8,
            length_field_size: LenFieldSize::ZeroBytes, // Invalid for variable size
        };
        let result =
            SomeIpMetadataBuilder::build_string_type_metadata(&someip_def, Type::TYPE_STRING);
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Invalid length field size for variable size type"
        );
    }

    #[test]
    fn test_build_array_type_metadata_bytes_field() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        let field_descriptor = message_descriptor.field_by_name("bytes_field").unwrap();

        let array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::PRIMITIVE(
                SomeIpPrimitiveTypeDefinition::U8,
            )),
            fixed_length: None,
            length_field_size: LenFieldSize::FourBytes,
        };

        let result = SomeIpMetadataBuilder::build_array_type_metadata(
            &array_type_def,
            field_descriptor.proto().type_(),
            &field_descriptor,
            field_descriptor.is_repeated(),
        )
        .unwrap();

        assert_eq!(result.someip_size_type, SomeIpSizeType::VARIABLE(LenFieldSize::FourBytes));
        assert_eq!(result.array_type, ArrayType::Bytes);
    }

    #[test]
    fn test_build_array_type_metadata_repeated_primitive() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        // repeated uint32
        let field_descriptor =
            message_descriptor.field_by_name("repeated_primitive_field").unwrap();

        let array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::PRIMITIVE(
                SomeIpPrimitiveTypeDefinition::U32,
            )),
            fixed_length: Some(10), // 10 elements
            length_field_size: LenFieldSize::ZeroBytes,
        };

        let result = SomeIpMetadataBuilder::build_array_type_metadata(
            &array_type_def,
            field_descriptor.proto().type_(),
            &field_descriptor,
            field_descriptor.is_repeated(),
        )
        .unwrap();

        assert_eq!(result.someip_size_type, SomeIpSizeType::FIXED(10));
    }

    #[test]
    fn test_build_array_type_metadata_repeated_string() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        let field_descriptor = message_descriptor.field_by_name("repeated_string_field").unwrap();

        // SOME/IP definition: array of string
        let string_type_def = SomeIpStringTypeDefinition {
            fixed_length: None,
            bom: StringType::UTF_8,
            length_field_size: LenFieldSize::TwoBytes, // Each string has a 2-byte length
        };

        let array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::STRING(string_type_def)),
            fixed_length: Some(5), // Array has fixed 5 elements
            length_field_size: LenFieldSize::ZeroBytes,
        };

        let result = SomeIpMetadataBuilder::build_array_type_metadata(
            &array_type_def,
            field_descriptor.proto().type_(),
            &field_descriptor,
            field_descriptor.is_repeated(),
        )
        .unwrap();

        // Array size type
        assert_eq!(result.someip_size_type, SomeIpSizeType::FIXED(5));

        // String element type and size
        match result.array_type {
            ArrayType::String(string_metadata) => {
                assert_eq!(
                    string_metadata,
                    StringTypeMetadata::new(SomeIpSizeType::VARIABLE(LenFieldSize::TwoBytes))
                );
            }
            _ => panic!("Wrong array type, expected String"),
        }
    }

    #[test]
    fn test_build_array_type_metadata_repeated_bytes() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        let field_descriptor = message_descriptor.field_by_name("repeated_bytes_field").unwrap();

        // SOME/IP definition: array of (array of u8)
        let inner_array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::PRIMITIVE(
                SomeIpPrimitiveTypeDefinition::U8,
            )),
            fixed_length: Some(20), // Inner arrays are fixed size
            length_field_size: LenFieldSize::ZeroBytes,
        };

        let outer_array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::ARRAY(inner_array_type_def)),
            fixed_length: None, // Outer array is variable size
            length_field_size: LenFieldSize::FourBytes,
        };

        let result = SomeIpMetadataBuilder::build_array_type_metadata(
            &outer_array_type_def,
            field_descriptor.proto().type_(),
            &field_descriptor,
            field_descriptor.is_repeated(),
        )
        .unwrap();

        // Outer array size type
        assert_eq!(result.someip_size_type, SomeIpSizeType::VARIABLE(LenFieldSize::FourBytes));

        // Inner array type and size
        match result.array_type {
            ArrayType::RepeatedBytes(nested_size_type) => {
                assert_eq!(nested_size_type, SomeIpSizeType::FIXED(20));
            }
            _ => panic!("Wrong array type, expected RepeatedBytes"),
        }
    }

    #[test]
    fn test_build_array_type_metadata_invalid_size_type() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        let field_descriptor = message_descriptor.field_by_name("bytes_field").unwrap();

        let array_type_def = SomeIpArrayTypeDefinition {
            array_type: Box::new(SomeIpMessageTypeDefinition::PRIMITIVE(
                SomeIpPrimitiveTypeDefinition::U8,
            )),
            fixed_length: None,
            length_field_size: LenFieldSize::ZeroBytes, // Invalid for variable size
        };

        let result = SomeIpMetadataBuilder::build_array_type_metadata(
            &array_type_def,
            field_descriptor.proto().type_(),
            &field_descriptor,
            field_descriptor.is_repeated(),
        );

        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Invalid length field size for variable size type"
        );
    }

    #[test]
    fn test_build_struct_type_metadata_success() {
        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Complex".to_string(),
            length_field_size: LenFieldSize::FourBytes,
            fields: vec![SomeIpStructFieldTypeDefinition {
                data_tag: None,
                field_name: "primitive_field".to_string(),
                field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                    SomeIpPrimitiveTypeDefinition::U32,
                ),
            }],
        };

        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");

        let result = SomeIpMetadataBuilder::build_struct_type_metadata(
            &message_descriptor,
            &someip_struct_def,
        )
        .unwrap();

        assert_eq!(result.someip_len_field_size, LenFieldSize::FourBytes);
        assert_eq!(result.fields.len(), 1);
        let field = &result.fields[0];
        assert_eq!(field.protobuf_field_number, 1);
        assert_eq!(
            field.field_type,
            FieldTypeMetadata::Primitive(
                PrimitiveTypeMetadata::new(SomeIpPrimitiveTypeDefinition::U32, Type::TYPE_UINT32)
                    .expect("PrimitiveTypeMetadata creation should succeed")
            )
        );
    }

    #[test]
    fn test_build_struct_type_metadata_multiple_fields() {
        let simple_struct_def = SomeIpStructTypeDefinition {
            name: "Simple".to_string(),
            length_field_size: LenFieldSize::ZeroBytes,
            fields: vec![SomeIpStructFieldTypeDefinition {
                data_tag: None,
                field_name: "val".to_string(),
                field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                    SomeIpPrimitiveTypeDefinition::U32,
                ),
            }],
        };

        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Complex".to_string(),
            length_field_size: LenFieldSize::FourBytes,
            fields: vec![
                SomeIpStructFieldTypeDefinition {
                    data_tag: None,
                    field_name: "primitive_field".to_string(),
                    field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                        SomeIpPrimitiveTypeDefinition::U32,
                    ),
                },
                SomeIpStructFieldTypeDefinition {
                    data_tag: None,
                    field_name: "repeated_primitive_field".to_string(),
                    field_type: SomeIpMessageTypeDefinition::ARRAY(SomeIpArrayTypeDefinition {
                        array_type: Box::new(SomeIpMessageTypeDefinition::PRIMITIVE(
                            SomeIpPrimitiveTypeDefinition::U32,
                        )),
                        fixed_length: None,
                        length_field_size: LenFieldSize::TwoBytes,
                    }),
                },
                SomeIpStructFieldTypeDefinition {
                    data_tag: None,
                    field_name: "struct_field".to_string(),
                    field_type: SomeIpMessageTypeDefinition::STRUCT(simple_struct_def),
                },
            ],
        };

        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");

        let result = SomeIpMetadataBuilder::build_struct_type_metadata(
            &message_descriptor,
            &someip_struct_def,
        )
        .unwrap();

        assert_eq!(result.someip_len_field_size, LenFieldSize::FourBytes);
        assert_eq!(result.fields.len(), 3);

        // Check fields were built correctly
        assert_eq!(result.fields[0].protobuf_field_number, 1);
        assert_eq!(
            result.fields[0].field_type,
            FieldTypeMetadata::Primitive(
                PrimitiveTypeMetadata::new(SomeIpPrimitiveTypeDefinition::U32, Type::TYPE_UINT32)
                    .expect("PrimitiveTypeMetadata creation should succeed")
            )
        );

        assert_eq!(result.fields[1].protobuf_field_number, 4);
        assert_eq!(
            result.fields[1].field_type,
            FieldTypeMetadata::Array(
                ArrayTypeMetadata::new_primitive(
                    SomeIpSizeType::VARIABLE(LenFieldSize::TwoBytes),
                    SomeIpPrimitiveTypeDefinition::U32,
                    Type::TYPE_UINT32
                )
                .expect("ArrayMetadata creation should succeed")
            )
        );

        assert_eq!(result.fields[2].protobuf_field_number, 7);
        assert_eq!(
            result.fields[2].field_type,
            FieldTypeMetadata::Struct(StructTypeMetadata::new(
                LenFieldSize::ZeroBytes,
                vec![FieldMetadata::new(
                    1,
                    FieldTypeMetadata::Primitive(
                        PrimitiveTypeMetadata::new(
                            SomeIpPrimitiveTypeDefinition::U32,
                            Type::TYPE_UINT32
                        )
                        .expect("PrimitiveTypeMetadata creation should succeed")
                    )
                )]
            ))
        );
    }

    #[test]
    fn test_build_struct_type_metadata_field_not_found() {
        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Complex".to_string(),
            length_field_size: LenFieldSize::FourBytes,
            fields: vec![SomeIpStructFieldTypeDefinition {
                data_tag: None,
                field_name: "non_existent_field".to_string(),
                field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                    SomeIpPrimitiveTypeDefinition::U32,
                ),
            }],
        };

        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");

        let result = SomeIpMetadataBuilder::build_struct_type_metadata(
            &message_descriptor,
            &someip_struct_def,
        );
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Could not find protobuf field with name \"non_existent_field\" in proto message \"test.Complex\""
        );
    }

    #[test]
    fn test_build_publication_metadata_no_mapping() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");
        let type_mapping = SomeIpTypeMapping::new(None);

        let size_metadata = SizeMetadata { message_size: 20, ..Default::default() };
        let publication_descriptor =
            PublicationDescriptor { message_descriptor: message_descriptor.clone(), size_metadata };

        let result = SomeIpPublicationMetadata::builder()
            .build_publication_metadata(&publication_descriptor, &type_mapping)
            .unwrap();

        assert_eq!(result.translation_metadata.someip_len_field_size, LenFieldSize::ZeroBytes);
        assert!(result.translation_metadata.fields.is_empty());
        assert_eq!(result.sdv_publication_size, 20);
    }

    #[test]
    fn test_build_publication_metadata_with_mapping() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Complex");

        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Complex".to_string(),
            length_field_size: LenFieldSize::FourBytes,
            fields: vec![SomeIpStructFieldTypeDefinition {
                data_tag: None,
                field_name: "primitive_field".to_string(),
                field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                    SomeIpPrimitiveTypeDefinition::U32,
                ),
            }],
        };
        let type_mapping = SomeIpTypeMapping::new(Some(someip_struct_def));

        let size_metadata = SizeMetadata { message_size: 100, ..Default::default() };
        let publication_descriptor =
            PublicationDescriptor { message_descriptor: message_descriptor.clone(), size_metadata };

        let result = SomeIpPublicationMetadata::builder()
            .build_publication_metadata(&publication_descriptor, &type_mapping)
            .unwrap();

        assert_eq!(result.translation_metadata.someip_len_field_size, LenFieldSize::FourBytes);
        assert_eq!(result.translation_metadata.fields.len(), 1);
        assert_eq!(result.sdv_publication_size, 100);
    }

    #[test]
    fn test_build_rpc_metadata_success() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Simple");

        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Simple".to_string(),
            length_field_size: LenFieldSize::ZeroBytes,
            fields: vec![SomeIpStructFieldTypeDefinition {
                data_tag: None,
                field_name: "val".to_string(),
                field_type: SomeIpMessageTypeDefinition::PRIMITIVE(
                    SomeIpPrimitiveTypeDefinition::U32,
                ),
            }],
        };

        let result = SomeIpMetadataBuilder::build_rpc_metadata(
            Some(&message_descriptor),
            Some(&someip_struct_def),
        )
        .unwrap();

        let translation_metadata = result.get_translation_metadata();
        assert_eq!(translation_metadata.someip_len_field_size, LenFieldSize::ZeroBytes);
        assert_eq!(translation_metadata.fields.len(), 1);
        assert_eq!(translation_metadata.fields[0].protobuf_field_number, 1);
    }

    #[test]
    fn test_build_rpc_metadata_no_params() {
        let result = SomeIpMetadataBuilder::build_rpc_metadata(None, None).unwrap();
        let translation_metadata = result.get_translation_metadata();
        assert_eq!(translation_metadata.someip_len_field_size, LenFieldSize::ZeroBytes);
        assert!(translation_metadata.fields.is_empty());
    }

    #[test]
    fn test_build_rpc_metadata_missing_descriptor() {
        let someip_struct_def = SomeIpStructTypeDefinition {
            name: "Simple".to_string(),
            length_field_size: LenFieldSize::ZeroBytes,
            fields: vec![],
        };

        let result = SomeIpMetadataBuilder::build_rpc_metadata(None, Some(&someip_struct_def));

        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Missing SOME/IP type definition for SOME/IP method."
        );
    }

    #[test]
    fn test_build_rpc_metadata_missing_mapping() {
        let file_proto = file_descriptor_for_test();
        let message_descriptor = get_message_descriptor(&file_proto, "Simple");

        let result = SomeIpMetadataBuilder::build_rpc_metadata(Some(&message_descriptor), None);

        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Missing SOME/IP method descriptor for SOME/IP method."
        );
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_field_numbers_reorder() {
        use protobuf::Message;

        let mut msg = DescriptorProto::new();
        msg.set_name("ReorderTest".to_string());
        msg.field.push(make_field("field1", 1, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None));
        msg.field.push(make_field("field2", 2, Type::TYPE_STRING, Label::LABEL_OPTIONAL, None));
        msg.field.push(make_field("field3", 3, Type::TYPE_INT32, Label::LABEL_OPTIONAL, None));

        let mut config = vsidl_v1::type_mapping::StructMessageConfig::new();
        config.field_numbers = vec![3, 1];
        msg.options
            .mut_or_insert_default()
            .mut_unknown_fields()
            .add_length_delimited(50300, config.write_to_bytes().unwrap());

        let mut file = FileDescriptorProto::new();
        file.set_name("test_reorder.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc = file_desc.message_by_package_relative_name("ReorderTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.fields.len(), 2);
        assert_eq!(metadata.fields[0].protobuf_field_number, 3);
        assert_eq!(metadata.fields[1].protobuf_field_number, 1);
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_default_ascending() {
        let mut msg = DescriptorProto::new();
        msg.set_name("AscendingTest".to_string());
        msg.field.push(make_field("field3", 3, Type::TYPE_INT32, Label::LABEL_OPTIONAL, None));
        msg.field.push(make_field("field1", 1, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None));
        msg.field.push(make_field("field2", 2, Type::TYPE_STRING, Label::LABEL_OPTIONAL, None));

        let mut file = FileDescriptorProto::new();
        file.set_name("test_ascending.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc = file_desc.message_by_package_relative_name("AscendingTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.fields.len(), 3);
        assert_eq!(metadata.fields[0].protobuf_field_number, 1);
        assert_eq!(metadata.fields[1].protobuf_field_number, 2);
        assert_eq!(metadata.fields[2].protobuf_field_number, 3);
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_len_field_size() {
        use protobuf::{EnumOrUnknown, Message};

        let mut msg = DescriptorProto::new();
        msg.set_name("ConfigTest".to_string());

        let field1 = make_field("field1", 1, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None);
        let field2 = make_field("field2", 2, Type::TYPE_STRING, Label::LABEL_OPTIONAL, None);

        msg.field.push(field1);
        msg.field.push(field2);

        let mut config = vsidl_v1::type_mapping::StructMessageConfig::new();
        config.len_field_size = Some(EnumOrUnknown::new(LengthFieldSize::FIELD_SIZE_TWO_BYTES));
        msg.options
            .mut_or_insert_default()
            .mut_unknown_fields()
            .add_length_delimited(50300, config.write_to_bytes().unwrap());

        let mut file = FileDescriptorProto::new();
        file.set_name("test_config.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc = file_desc.message_by_package_relative_name("ConfigTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.someip_len_field_size, LenFieldSize::TwoBytes);
        assert_eq!(metadata.fields.len(), 2);
        assert_eq!(metadata.fields[0].protobuf_field_number, 1);
        assert_eq!(metadata.fields[1].protobuf_field_number, 2);
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_numeric_type_and_defaults() {
        use protobuf::Enum;

        let mut msg = DescriptorProto::new();
        msg.set_name("NumericTest".to_string());

        let mut field1 = make_field("field1", 1, Type::TYPE_INT32, Label::LABEL_OPTIONAL, None);
        field1
            .options
            .mut_or_insert_default()
            .mut_unknown_fields()
            .add_varint(50300, NumericType::NUMERIC_INT8.value() as u64);

        let field2 = make_field("field2", 2, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None);
        let field3 = make_field("field3", 3, Type::TYPE_SINT32, Label::LABEL_OPTIONAL, None);

        msg.field.push(field1);
        msg.field.push(field2);
        msg.field.push(field3);

        let mut file = FileDescriptorProto::new();
        file.set_name("test_numeric.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc = file_desc.message_by_package_relative_name("NumericTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.fields.len(), 3);
        assert_eq!(
            metadata.fields[0].field_type,
            FieldTypeMetadata::Primitive(
                PrimitiveTypeMetadata::new(SomeIpPrimitiveTypeDefinition::I8, Type::TYPE_INT32)
                    .unwrap()
            )
        );
        assert_eq!(
            metadata.fields[1].field_type,
            FieldTypeMetadata::Primitive(
                PrimitiveTypeMetadata::new(SomeIpPrimitiveTypeDefinition::U32, Type::TYPE_UINT32)
                    .unwrap()
            )
        );
        assert_eq!(
            metadata.fields[2].field_type,
            FieldTypeMetadata::Primitive(
                PrimitiveTypeMetadata::new(SomeIpPrimitiveTypeDefinition::I32, Type::TYPE_SINT32)
                    .unwrap()
            )
        );
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_nested_struct_message_mapping() {
        use protobuf::Message;
        use vsidl_v1::type_mapping::StructFieldConfig;

        let mut child_default_msg = DescriptorProto::new();
        child_default_msg.set_name("ChildDefault".to_string());
        child_default_msg.field.push(make_field(
            "x",
            1,
            Type::TYPE_INT32,
            Label::LABEL_OPTIONAL,
            None,
        ));

        let mut child_custom_msg = DescriptorProto::new();
        child_custom_msg.set_name("ChildCustom".to_string());
        child_custom_msg.field.push(make_field(
            "y",
            1,
            Type::TYPE_STRING,
            Label::LABEL_OPTIONAL,
            None,
        ));

        let mut parent_msg = DescriptorProto::new();
        parent_msg.set_name("Parent".to_string());

        let mut field1 = make_field(
            "child_singular",
            1,
            Type::TYPE_MESSAGE,
            Label::LABEL_OPTIONAL,
            Some(".ChildDefault"),
        );
        let mut struct_config1 = StructFieldConfig::new();
        struct_config1.message_mapping = Some("ChildCustom".to_string());
        field1
            .options
            .mut_or_insert_default()
            .mut_unknown_fields()
            .add_length_delimited(50303, struct_config1.write_to_bytes().unwrap());

        let mut field2 = make_field(
            "child_repeated",
            2,
            Type::TYPE_MESSAGE,
            Label::LABEL_REPEATED,
            Some(".ChildDefault"),
        );
        let mut struct_config2 = StructFieldConfig::new();
        struct_config2.message_mapping = Some("ChildCustom".to_string());
        field2
            .options
            .mut_or_insert_default()
            .mut_unknown_fields()
            .add_length_delimited(50303, struct_config2.write_to_bytes().unwrap());

        parent_msg.field.push(field1);
        parent_msg.field.push(field2);

        let mut file = FileDescriptorProto::new();
        file.set_name("test_mapping.proto".to_string());
        file.message_type.push(child_default_msg);
        file.message_type.push(child_custom_msg);
        file.message_type.push(parent_msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let parent_desc = file_desc.message_by_package_relative_name("Parent").unwrap();
        let custom_desc = file_desc.message_by_package_relative_name("ChildCustom").unwrap();

        let mut mock_provider = MockVsidlConfigProvider::new();
        let custom_desc_clone = custom_desc.clone();
        mock_provider
            .expect_get_message_descriptor()
            .with(mockall::predicate::always(), mockall::predicate::eq("ChildCustom"))
            .returning(move |_, _| Ok(custom_desc_clone.clone()));

        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &parent_desc,
            &mock_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.fields.len(), 2);

        match &metadata.fields[0].field_type {
            FieldTypeMetadata::Struct(nested) => {
                assert_eq!(nested.fields.len(), 1);
                assert_eq!(nested.fields[0].protobuf_field_number, 1);
                assert!(matches!(nested.fields[0].field_type, FieldTypeMetadata::String(_)));
            }
            _ => panic!("Expected FieldTypeMetadata::Struct for field 1"),
        }

        match &metadata.fields[1].field_type {
            FieldTypeMetadata::Array(array_meta) => match &array_meta.array_type {
                ArrayType::Struct(nested) => {
                    assert_eq!(nested.fields.len(), 1);
                    assert_eq!(nested.fields[0].protobuf_field_number, 1);
                    assert!(matches!(nested.fields[0].field_type, FieldTypeMetadata::String(_)));
                }
                _ => panic!("Expected ArrayType::Struct for field 2"),
            },
            _ => panic!("Expected FieldTypeMetadata::Array for field 2"),
        }
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_skip_translation() {
        let mut msg = DescriptorProto::new();
        msg.set_name("SkipTest".to_string());

        let field1 = make_field("field1", 1, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None);
        let mut field2 = make_field("field2", 2, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None);
        field2.options.mut_or_insert_default().mut_unknown_fields().add_varint(50304, 1); // skip_translation = true
        let field3 = make_field("field3", 3, Type::TYPE_UINT32, Label::LABEL_OPTIONAL, None);

        msg.field.push(field1);
        msg.field.push(field2);
        msg.field.push(field3);

        let mut file = FileDescriptorProto::new();
        file.set_name("test_skip.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc = file_desc.message_by_package_relative_name("SkipTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &SomeIpTranslationDefaults::default(),
        )
        .await
        .unwrap();

        assert_eq!(metadata.fields.len(), 3);
        assert!(!metadata.fields[0].skip_translation);
        assert!(metadata.fields[1].skip_translation);
        assert!(!metadata.fields[2].skip_translation);
    }

    #[tokio::test]
    async fn test_build_struct_from_annotations_custom_defaults() {
        let mut msg = DescriptorProto::new();
        msg.set_name("CustomDefaultsTest".to_string());

        // Field 1: string without string_config (should use default_string_length_field_size)
        msg.field.push(make_field("str_field", 1, Type::TYPE_STRING, Label::LABEL_OPTIONAL, None));
        // Field 2: repeated int without array_config (should use default_array_length_field_size)
        msg.field.push(make_field("arr_field", 2, Type::TYPE_UINT32, Label::LABEL_REPEATED, None));

        let mut file = FileDescriptorProto::new();
        file.set_name("test_custom_defaults.proto".to_string());
        file.message_type.push(msg);

        let file_desc = FileDescriptor::new_dynamic(file, &[]).unwrap();
        let message_desc =
            file_desc.message_by_package_relative_name("CustomDefaultsTest").unwrap();

        let config_provider = MockVsidlConfigProvider::new();
        let broker_fqin = test_broker_fqin();

        let custom_defaults = SomeIpTranslationDefaults {
            endianness: someip_config::serde_config::ffi::Endianness::LittleEndian,
            string_encoding: StringType::UTF_16_LE,
            string_length_field_size: LenFieldSize::TwoBytes,
            array_length_field_size: LenFieldSize::OneByte,
            struct_length_field_size: LenFieldSize::FourBytes,
            default_sd_minor_version_mode:
                someip_config::broker_params::SdMinorVersionMode::MinimumMinorVersion,
        };

        let metadata = SomeIpMetadataBuilder::build_struct_type_metadata_from_annotations(
            &message_desc,
            &config_provider,
            &broker_fqin,
            &custom_defaults,
        )
        .await
        .unwrap();

        // Struct without message_config should have struct_length_field_size from defaults (FourBytes)
        assert_eq!(metadata.someip_len_field_size, LenFieldSize::FourBytes);

        // String field without string_config should have string_length_field_size from defaults (TwoBytes)
        match &metadata.fields[0].field_type {
            FieldTypeMetadata::String(str_meta) => {
                assert_eq!(
                    str_meta.someip_size_type,
                    SomeIpSizeType::VARIABLE(LenFieldSize::TwoBytes)
                );
            }
            _ => panic!("Expected FieldTypeMetadata::String"),
        }

        // Array field without array_config should have array_length_field_size from defaults (OneByte)
        match &metadata.fields[1].field_type {
            FieldTypeMetadata::Array(arr_meta) => {
                assert_eq!(
                    arr_meta.someip_size_type,
                    SomeIpSizeType::VARIABLE(LenFieldSize::OneByte)
                );
            }
            _ => panic!("Expected FieldTypeMetadata::Array"),
        }
    }
}
