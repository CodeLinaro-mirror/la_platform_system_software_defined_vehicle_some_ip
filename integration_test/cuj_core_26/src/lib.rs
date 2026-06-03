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
//!  SOME/IP sample client for CUJ_CORE-26.

use futures::StreamExt;

use sdv_mw_rs_com_android_sdv_sample_someip_service_bundle_cuj26::{
    PublisherDescriptors, SubscriberDescriptors,
};

use sdv::mw::SdvComms;
use sdv::mw::clientlib;

use someip_messages_catalog::cuj26_message::{Cuj26SdvPayload, Cuj26SomeIpPayload};
use tokio::time::Duration;

const PUBLISH_INTERVAL_MILLIS: u64 = 250;
const PUBLISH_MESSAGE_SIZE_BYTES: usize = 300000;
const PUBLISH_VALUE: u8 = 42;

struct SampleServiceBundle {
    context: ContextRef,
}

sdv::lifecycle::register_service_bundle!(SampleServiceBundle);

impl ServiceBundle for SampleServiceBundle {
    fn new(context: ContextRef) -> Self {
        log::info!("Creating {}.", context.get_self_fqin());
        Self { context }
    }

    fn on_start(&mut self) {
        log::info!("Starting {}.", self.context.get_self_fqin());

        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the tokio runtime!");
        };
        let context = self.context;
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                // SdvComms requires a running binder thread.
                binder::ProcessState::start_thread_pool();
                let sdv_comms = SdvComms { context };

                bundle_main(sdv_comms).await;
                log::info!("Stopped execution of bundle {}.", context.get_self_fqin());
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        log::info!("Stopping {}.", self.context.get_self_fqin());
    }
}

/// Main entry point for service bundle
async fn bundle_main(sdv_comms: SdvComms) {
    let mut registration_event_stream = clientlib::create_registration_event_stream(
        &sdv_comms,
        SubscriberDescriptors::<Cuj26SomeIpPayload>::CUJ26_SOME_IP_PAYLOAD,
    )
    .await
    .expect("Availability event stream should be created");

    let payload_publisher = clientlib::create_publisher(
        &sdv_comms,
        PublisherDescriptors::<Cuj26SdvPayload>::CUJ26_SDV_PAYLOAD,
    )
    .await
    .expect("CUJ26 publisher must be created");

    tokio::spawn(async move { publish(payload_publisher).await });

    log::info!("Waiting for CUJ26 SOME/IP publisher");
    loop {
        if let Some(sdv::mw::Availability::Available) = registration_event_stream.next().await {
            break;
        } else {
            log::info!("Received a change in publication availablility, not started yet");
        }
    }
    log::info!("CUJ26 SOME/IP payload publisher is registered!");

    let payload_observer = clientlib::create_observer(
        &sdv_comms,
        SubscriberDescriptors::<Cuj26SomeIpPayload>::CUJ26_SOME_IP_PAYLOAD,
        &sdv::mw::SubscribeOptions::default(),
    )
    .await
    .expect("Unable to create observer");

    tokio::spawn(async move { monitor_publication(payload_observer).await });

    std::future::pending::<()>().await;
}

fn create_load() -> Option<Vec<u8>> {
    if PUBLISH_MESSAGE_SIZE_BYTES > 0 && PUBLISH_MESSAGE_SIZE_BYTES < 1000000 {
        Some(vec![PUBLISH_VALUE; PUBLISH_MESSAGE_SIZE_BYTES])
    } else {
        log::error!("Payload is out of bounds, setting empty payload");
        None
    }
}

async fn publish(payload_publisher: sdv::mw::Publisher<Cuj26SdvPayload>) {
    let publish_payload = Cuj26SdvPayload {
        value: PUBLISH_VALUE.to_string(),
        load: create_load(),
        ..Default::default()
    };

    loop {
        tokio::time::sleep(Duration::from_millis(PUBLISH_INTERVAL_MILLIS)).await;
        if let Err(err) = payload_publisher.publish(&publish_payload) {
            log::error!("Error publishing {err:?}");
        } else {
            log::info!("Published payload susccessfully");
        }
    }
}

async fn monitor_publication(
    mut payload_observer: std::pin::Pin<
        Box<
            dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<Cuj26SomeIpPayload>>>
                + Send,
        >,
    >,
) {
    let mut messages_received: usize = 0;
    let mut errors_detected: usize = 0;
    loop {
        match payload_observer.next().await {
            Some(Ok(messages)) => {
                messages_received = messages_received.saturating_add(messages.len());
                log::info!("So far received {messages_received} messages successfully!");
                for message in messages {
                    log::info!(
                        "Message has value {} and payload length {}",
                        message.value,
                        message.load.map_or(0, |payload| payload.len())
                    );
                }
                if messages_received == usize::MAX {
                    log::info!(
                        "Received {messages_received} successfully, restarting message count at 0"
                    );
                    messages_received = 0;
                    errors_detected = 0;
                }
            }
            Some(Err(e)) => {
                errors_detected = errors_detected.saturating_add(1);
                log::error!("Received error! - {e:?}");
                log::error!("So far received {errors_detected} errors!");
            }
            _ => {
                log::error!("Got none on Cuj26SomeIpPayload observer");
            }
        }
    }
}
