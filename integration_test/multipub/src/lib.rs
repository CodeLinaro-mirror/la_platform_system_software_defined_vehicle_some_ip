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
//!  SOME/IP sample publisher of multi-pub topic `Temperature`

use sdv_mw_rs_com_android_sdv_sample_someip_temperature_sensor::PublisherDescriptors;

use sdv::mw::SdvComms;
use sdv::mw::clientlib;

use someip_messages_catalog::temperature::Temperature;
use tokio::time::Duration;
use tokio_util::sync::CancellationToken;

const PUBLISH_INTERVAL_MILLIS: u64 = 250;
const TEMPERATURE_VALUE: f32 = 25.0;

struct SampleServiceBundle {
    context: ContextRef,
    cancellation_token: CancellationToken,
    publisher_id: u32,
}

sdv::lifecycle::register_service_bundle!(SampleServiceBundle);

impl ServiceBundle for SampleServiceBundle {
    fn new(context: ContextRef) -> Self {
        let mut publisher_id = 42;
        let instance_last_char = context.get_self_fqin().get_service_instance_name().chars().last();

        if let Some(last_char) = instance_last_char {
            publisher_id = last_char.to_digit(10).unwrap_or(42);
        }

        log::debug!("Creating {}.", context.get_self_fqin());
        Self { context, cancellation_token: CancellationToken::new(), publisher_id }
    }

    fn on_start(&mut self) {
        log::debug!("Starting temperature sensor");

        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the tokio runtime!");
        };
        let context = self.context;
        let cancellation_token = self.cancellation_token.clone();
        let publisher_id = self.publisher_id;
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let sdv_comms = SdvComms { context };
                tokio::select! {
                    _ = bundle_main(&sdv_comms, publisher_id) => (),
                    _ = cancellation_token.cancelled() => (),
                };
                log::debug!("Stopped execution of bundle {}.", context.get_self_fqin());
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        log::debug!("Stopping {}.", self.context.get_self_fqin());
        self.cancellation_token.cancel();
    }
}

/// Main entry point for service bundle
async fn bundle_main(sdv_comms: &SdvComms, publisher_id: u32) {
    let payload_publisher =
        clientlib::create_publisher(sdv_comms, PublisherDescriptors::<Temperature>::TEMPERATURE)
            .await
            .expect("Temperature publisher must be created");

    publish(payload_publisher, publisher_id).await;
}

async fn publish(payload_publisher: sdv::mw::Publisher<Temperature>, publisher_id: u32) {
    let publish_payload =
        Temperature { publisher_id, temperature: TEMPERATURE_VALUE, ..Default::default() };

    loop {
        tokio::time::sleep(Duration::from_millis(PUBLISH_INTERVAL_MILLIS)).await;
        if let Err(err) = payload_publisher.publish(&publish_payload) {
            log::error!("Error publishing {err:?}");
        } else {
            log::debug!("Published payload successfully");
        }
    }
}
