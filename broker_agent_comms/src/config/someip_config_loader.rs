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

//! Loader and defaults for SOME/IP Broker configuration.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use log::warn;
use someip_config::broker_params::SdMinorVersionMode;
use someip_config::serde_config::ffi::{Endianness, LenFieldSize, StringType};
use vsidl_v1::broker_config::{
    Endianness as ProtoEndianness, LengthFieldSize as ProtoLengthFieldSize, SdMode as ProtoSdMode,
    SomeIpConfiguration, StringEncoding as ProtoStringEncoding,
};

use google_sdv_service_bundles_registry::aidl::google::sdv::service_bundles_registry::IRegistry::{
    BpRegistry, IRegistry,
};

static SOMEIP_CONFIG_PATH: &str = "someip_config_path";

/// Default configuration parameters for SOME/IP translation and broker behavior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SomeIpTranslationDefaults {
    pub endianness: Endianness,
    pub string_encoding: StringType,
    pub string_length_field_size: LenFieldSize,
    pub array_length_field_size: LenFieldSize,
    pub struct_length_field_size: LenFieldSize,
    pub default_sd_minor_version_mode: SdMinorVersionMode,
}

impl Default for SomeIpTranslationDefaults {
    fn default() -> Self {
        Self {
            endianness: Endianness::BigEndian,
            string_encoding: StringType::UTF_8,
            string_length_field_size: LenFieldSize::FourBytes,
            array_length_field_size: LenFieldSize::FourBytes,
            struct_length_field_size: LenFieldSize::ZeroBytes,
            default_sd_minor_version_mode: SdMinorVersionMode::ExactOrAnyMinorVersion,
        }
    }
}

impl TryFrom<&SomeIpConfiguration> for SomeIpTranslationDefaults {
    type Error = anyhow::Error;

    fn try_from(config: &SomeIpConfiguration) -> Result<Self> {
        let endianness = match config.endianness.enum_value() {
            Ok(ProtoEndianness::ENDIANNESS_LITTLE_ENDIAN) => Endianness::LittleEndian,
            Ok(ProtoEndianness::ENDIANNESS_BIG_ENDIAN) => Endianness::BigEndian,
            _ => {
                warn!(
                    "Endianness unspecified or unknown in SomeIpConfiguration, assuming BigEndian"
                );
                Endianness::BigEndian
            }
        };

        let string_encoding = match config.encoding.enum_value() {
            Ok(ProtoStringEncoding::ENCODING_UTF8) => StringType::UTF_8,
            Ok(ProtoStringEncoding::ENCODING_UTF16_LE) => StringType::UTF_16_LE,
            Ok(ProtoStringEncoding::ENCODING_UTF16_BE) => StringType::UTF_16_BE,
            _ => {
                warn!(
                    "StringEncoding unspecified or unknown in SomeIpConfiguration, assuming UTF-8"
                );
                StringType::UTF_8
            }
        };

        let string_length_field_size = match config.default_string_length_field_size.enum_value() {
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ZERO_BYTES) => {
                bail!(
                    "Invalid SomeIpConfiguration: default_string_length_field_size cannot be FIELD_SIZE_ZERO_BYTES (strings have dynamic length by default)"
                );
            }
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ONE_BYTE) => LenFieldSize::OneByte,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_TWO_BYTES) => LenFieldSize::TwoBytes,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_FOUR_BYTES) => LenFieldSize::FourBytes,
            _ => {
                warn!(
                    "default_string_length_field_size unspecified or unknown in SomeIpConfiguration, assuming FourBytes"
                );
                LenFieldSize::FourBytes
            }
        };

        let array_length_field_size = match config.default_array_length_field_size.enum_value() {
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ZERO_BYTES) => {
                bail!(
                    "Invalid SomeIpConfiguration: default_array_length_field_size cannot be FIELD_SIZE_ZERO_BYTES (arrays have dynamic length by default)"
                );
            }
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ONE_BYTE) => LenFieldSize::OneByte,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_TWO_BYTES) => LenFieldSize::TwoBytes,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_FOUR_BYTES) => LenFieldSize::FourBytes,
            _ => {
                warn!(
                    "default_array_length_field_size unspecified or unknown in SomeIpConfiguration, assuming FourBytes"
                );
                LenFieldSize::FourBytes
            }
        };

        let struct_length_field_size = match config.default_struct_length_field_size.enum_value() {
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ZERO_BYTES) => LenFieldSize::ZeroBytes,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_ONE_BYTE) => LenFieldSize::OneByte,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_TWO_BYTES) => LenFieldSize::TwoBytes,
            Ok(ProtoLengthFieldSize::FIELD_SIZE_FOUR_BYTES) => LenFieldSize::FourBytes,
            _ => {
                warn!(
                    "default_struct_length_field_size unspecified or unknown in SomeIpConfiguration, assuming ZeroBytes"
                );
                LenFieldSize::ZeroBytes
            }
        };

        let default_sd_minor_version_mode = match config.default_sd_mode.enum_value() {
            Ok(ProtoSdMode::SD_MODE_EXACT_OR_ANY_MINOR_VERSION) => {
                SdMinorVersionMode::ExactOrAnyMinorVersion
            }
            Ok(ProtoSdMode::SD_MODE_MINIMUM_MINOR_VERSION) => {
                SdMinorVersionMode::MinimumMinorVersion
            }
            _ => SdMinorVersionMode::ExactOrAnyMinorVersion,
        };

        Ok(Self {
            endianness,
            string_encoding,
            string_length_field_size,
            array_length_field_size,
            struct_length_field_size,
            default_sd_minor_version_mode,
        })
    }
}

impl TryFrom<SomeIpConfiguration> for SomeIpTranslationDefaults {
    type Error = anyhow::Error;

    fn try_from(config: SomeIpConfiguration) -> Result<Self> {
        Self::try_from(&config)
    }
}

/// Parses a `SomeIpConfiguration` from a textproto string.
pub(crate) fn parse_someip_configuration_from_str(text: &str) -> Result<SomeIpConfiguration> {
    protobuf::text_format::parse_from_str::<SomeIpConfiguration>(text)
        .context("Failed to parse SomeIpConfiguration from textproto")
}

/// Reads a `SomeIpConfiguration` textproto file from the filesystem.
pub(crate) fn read_someip_configuration_from_file(
    path: impl AsRef<Path>,
) -> Result<SomeIpConfiguration> {
    let content = std::fs::read_to_string(path.as_ref()).with_context(|| {
        format!("Failed to read SomeIpConfiguration file at {:?}", path.as_ref())
    })?;
    parse_someip_configuration_from_str(&content)
}

/// Connects to the Service Bundle Registry and loads the `SomeIpTranslationDefaults` from the SOME/IP broker configuration APEX.
pub(crate) fn load_someip_defaults_from_sbr(
    broker_package: &str,
    broker_bundle: &str,
) -> Result<SomeIpTranslationDefaults> {
    let descriptor = format!("{}/default", <BpRegistry as IRegistry>::get_descriptor());
    let registry = binder::wait_for_interface::<dyn IRegistry>(&descriptor).with_context(|| {
        format!("Failed to find Service Bundles Registry interface at {descriptor}")
    })?;

    let available_bundles = registry
        .getAvailableServiceBundlesMetadata()
        .with_context(|| "Failed to get available service bundles metadata from SBR")?;

    let broker_metadata = available_bundles
        .into_iter()
        .find(|b| b.packageName == broker_package && b.name == broker_bundle)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "SOME/IP broker configuration bundle not found in SBR (package: {broker_package}, bundle: {broker_bundle})"
            )
        })?;

    // Determine config path from custom metadata or standard APEX location
    let apex_dir = PathBuf::from(format!("/apex/{}", broker_metadata.packageName));

    if let Some(kv) = broker_metadata.customMetadata.iter().find(|kv| kv.key == SOMEIP_CONFIG_PATH)
    {
        let config_path = apex_dir.join(&kv.value);
        let config = read_someip_configuration_from_file(&config_path)?;
        SomeIpTranslationDefaults::try_from(&config)
    } else {
        bail!(
            "No property with value \"someip_config_path\" found in custom metadata of SOME/IP broker configuration APEX"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_someip_configuration() {
        let textproto = r#"
            endianness: ENDIANNESS_LITTLE_ENDIAN
            encoding: ENCODING_UTF16_LE
            default_string_length_field_size: FIELD_SIZE_TWO_BYTES
            default_array_length_field_size: FIELD_SIZE_ONE_BYTE
            default_struct_length_field_size: FIELD_SIZE_FOUR_BYTES
            default_sd_mode: SD_MODE_MINIMUM_MINOR_VERSION
        "#;
        let config = parse_someip_configuration_from_str(textproto).unwrap();
        let defaults = SomeIpTranslationDefaults::try_from(config).unwrap();

        assert_eq!(defaults.endianness, Endianness::LittleEndian);
        assert_eq!(defaults.string_encoding, StringType::UTF_16_LE);
        assert_eq!(defaults.string_length_field_size, LenFieldSize::TwoBytes);
        assert_eq!(defaults.array_length_field_size, LenFieldSize::OneByte);
        assert_eq!(defaults.struct_length_field_size, LenFieldSize::FourBytes);
        assert_eq!(defaults.default_sd_minor_version_mode, SdMinorVersionMode::MinimumMinorVersion);
    }

    #[test]
    fn test_fallbacks_for_unspecified_and_unknown_fields() {
        let textproto = r#"
            endianness: ENDIANNESS_UNKNOWN
            encoding: ENCODING_UNKNOWN
            default_string_length_field_size: FIELD_SIZE_UNKNOWN
            default_array_length_field_size: FIELD_SIZE_UNKNOWN
            default_struct_length_field_size: FIELD_SIZE_UNKNOWN
            default_sd_mode: SD_MODE_UNKNOWN
        "#;
        let config = parse_someip_configuration_from_str(textproto).unwrap();
        let defaults = SomeIpTranslationDefaults::try_from(config).unwrap();

        // Fallbacks:
        assert_eq!(defaults.endianness, Endianness::BigEndian);
        assert_eq!(defaults.string_encoding, StringType::UTF_8);
        assert_eq!(defaults.string_length_field_size, LenFieldSize::FourBytes);
        assert_eq!(defaults.array_length_field_size, LenFieldSize::FourBytes);
        assert_eq!(defaults.struct_length_field_size, LenFieldSize::ZeroBytes);
        assert_eq!(
            defaults.default_sd_minor_version_mode,
            SdMinorVersionMode::ExactOrAnyMinorVersion
        );
    }

    #[test]
    fn test_reject_zero_bytes_for_string_length_field_size() {
        let textproto = r#"
            endianness: ENDIANNESS_BIG_ENDIAN
            default_string_length_field_size: FIELD_SIZE_ZERO_BYTES
        "#;
        let config = parse_someip_configuration_from_str(textproto).unwrap();
        let result = SomeIpTranslationDefaults::try_from(config);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("default_string_length_field_size"));
    }

    #[test]
    fn test_reject_zero_bytes_for_array_length_field_size() {
        let textproto = r#"
            endianness: ENDIANNESS_BIG_ENDIAN
            default_array_length_field_size: FIELD_SIZE_ZERO_BYTES
        "#;
        let config = parse_someip_configuration_from_str(textproto).unwrap();
        let result = SomeIpTranslationDefaults::try_from(config);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("default_array_length_field_size"));
    }

    #[test]
    fn test_default_trait_implementation() {
        let defaults = SomeIpTranslationDefaults::default();
        assert_eq!(defaults.endianness, Endianness::BigEndian);
        assert_eq!(defaults.string_encoding, StringType::UTF_8);
        assert_eq!(defaults.string_length_field_size, LenFieldSize::FourBytes);
        assert_eq!(defaults.array_length_field_size, LenFieldSize::FourBytes);
        assert_eq!(defaults.struct_length_field_size, LenFieldSize::ZeroBytes);
        assert_eq!(
            defaults.default_sd_minor_version_mode,
            SdMinorVersionMode::ExactOrAnyMinorVersion
        );
    }
}
