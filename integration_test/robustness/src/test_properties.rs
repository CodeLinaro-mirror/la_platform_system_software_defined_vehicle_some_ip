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

use std::sync::Arc;

use log::{error, warn};

use crate::controller::{ITestController, create_test_controller};

const CHECKER_MODE_PROP: &str = "persist.com.sdv.google.sample.checker_mode";
const CHECKER_CUJ_PROP: &str = "persist.com.sdv.google.sample.checker_cuj";

const DEFAULT_CHECKER_MODE: u32 = 0;
const DEFAULT_CHECKER_CUJ: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckerMode {
    Observer = 0,
    Reader = 1,
    Server = 2,
}

impl From<u32> for CheckerMode {
    fn from(v: u32) -> Self {
        match v {
            x if x == CheckerMode::Observer as u32 => CheckerMode::Observer,
            x if x == CheckerMode::Reader as u32 => CheckerMode::Reader,
            x if x == CheckerMode::Server as u32 => CheckerMode::Server,
            x => {
                warn!("Unknown value {x} set for CheckerMode, using default observer mode");
                CheckerMode::Observer
            }
        }
    }
}

pub(crate) fn get_checker_mode() -> CheckerMode {
    let value = match rustutils::android::system_properties::read(CHECKER_MODE_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                error!("Error while parsing property {CHECKER_MODE_PROP} - {e:?}");
                warn!("Using default mode");
                DEFAULT_CHECKER_MODE
            }
        },
        _ => {
            warn!("Property {CHECKER_MODE_PROP} not set, using default mode");
            DEFAULT_CHECKER_MODE
        }
    };
    CheckerMode::try_from(value)
        .inspect_err(|_| error!("Unrecognized value for {CHECKER_MODE_PROP}, using default mode"))
        .unwrap_or(CheckerMode::Observer)
}

pub(crate) fn get_checker_controller() -> Arc<dyn ITestController> {
    let value = match rustutils::android::system_properties::read(CHECKER_CUJ_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                error!("Error while parsing property {CHECKER_CUJ_PROP} - {e:?}");
                warn!("Using default mode");
                DEFAULT_CHECKER_CUJ
            }
        },
        _ => {
            warn!("Property {CHECKER_CUJ_PROP} not set, using default mode");
            DEFAULT_CHECKER_CUJ
        }
    };
    create_test_controller(value)
}
