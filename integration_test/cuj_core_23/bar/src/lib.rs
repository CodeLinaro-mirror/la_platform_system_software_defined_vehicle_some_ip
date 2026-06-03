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
//!  SOME/IP sample subscriber and client for CUJ_CORE-23.

use com_android_sdv_someip_cuj23_some_ip_interface_rpc::Client;
use sdv_mw_rs_com_android_sdv_sample_someip_service_bundle_cuj23_bar::{
    ClientDescriptors, SubscriberDescriptors,
};

use sdv::mw::ClientOptions;
use sdv::mw::SdvComms;
use sdv::mw::clientlib;

use futures::StreamExt;

use someip_messages_catalog::cuj23_someip_message::{Cuj23SomeIpPayload, DoubleNumRequest};
use tokio::time::Duration;

const REQUEST_INTERVAL_MILLIS: u64 = 1000;

struct SampleServiceBundle {
    context: ContextRef,
}

sdv::lifecycle::register_service_bundle!(SampleServiceBundle);

impl ServiceBundle for SampleServiceBundle {
    fn new(context: ContextRef) -> Self {
        log::debug!("Creating {}.", context.get_self_fqin());
        Self { context }
    }

    fn on_start(&mut self) {
        log::debug!("Starting {}.", self.context.get_self_fqin());

        let Ok(runtime) =
            tokio::runtime::Builder::new_current_thread().enable_time().enable_io().build()
        else {
            panic!("Failed to start the tokio runtime!");
        };
        let context = self.context;
        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let sdv_comms = SdvComms { context };
                bundle_main(sdv_comms).await;
                log::debug!("Stopped execution of bundle {}.", context.get_self_fqin());
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        log::debug!("Stopping {}.", self.context.get_self_fqin());
    }
}

async fn wait_for_cuj_topic(sdv_comms: &SdvComms) {
    let mut registration_event_stream = clientlib::create_registration_event_stream(
        sdv_comms,
        SubscriberDescriptors::<Cuj23SomeIpPayload>::CUJ23_SOME_IP_PAYLOAD,
    )
    .await
    .expect("Availability event stream should be created");

    log::debug!("Waiting for CUJ23 SOME/IP publisher");
    loop {
        if let Some(sdv::mw::Availability::Available) = registration_event_stream.next().await {
            break;
        } else {
            log::debug!("Received a change in publication availablility, not started yet");
        }
    }
}

async fn wait_for_cuj_channel(sdv_comms: &SdvComms) {
    let mut server_registration_stream = clientlib::create_server_registration_event_stream(
        sdv_comms,
        ClientDescriptors::<Client>::CUJ23_SOME_IP_INTERFACE,
    )
    .await
    .expect("Server registration event stream should be created");

    log::debug!("Waiting for CUJ23 SOME/IP server");
    loop {
        if let Some(sdv::mw::Availability::Available) = server_registration_stream.next().await {
            break;
        } else {
            log::debug!("Received a change in server availablility, not started yet");
        }
    }
}

/// Main entry point for service bundle
async fn bundle_main(sdv_comms: SdvComms) {
    wait_for_cuj_topic(&sdv_comms).await;
    log::debug!("CUJ23 SOME/IP topic is registered!");

    let payload_observer = clientlib::create_observer(
        &sdv_comms,
        SubscriberDescriptors::<Cuj23SomeIpPayload>::CUJ23_SOME_IP_PAYLOAD,
        &sdv::mw::SubscribeOptions::default(),
    )
    .await
    .expect("Unable to create observer");
    tokio::spawn(async move { monitor_publication(payload_observer).await });

    wait_for_cuj_channel(&sdv_comms).await;
    log::debug!("CUJ23 SOME/IP channel is registered!");

    let client = clientlib::create_rpc_client(
        &sdv_comms,
        ClientDescriptors::<Client>::CUJ23_SOME_IP_INTERFACE,
        ClientOptions::builder().timeout_in_sec(3).build().expect("invalid ClientOptions"),
    )
    .await
    .expect("Client should be created");

    let mut request = 0;

    loop {
        tokio::time::sleep(Duration::from_millis(REQUEST_INTERVAL_MILLIS)).await;
        let rpc_request = DoubleNumRequest { request, ..Default::default() };
        log::info!("Sending request to double value {request}");
        match client.DoubleNum(&rpc_request).await {
            Ok(response) => {
                log::info!("Received response {}", response.response);
                request += 1;
            }
            Err(e) => {
                log::error!("Received error on RPC Request! - {e:?}");
            }
        }
    }
}

async fn monitor_publication(
    mut payload_observer: std::pin::Pin<
        Box<
            dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<Cuj23SomeIpPayload>>>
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
                log::debug!("So far received {messages_received} messages successfully!");
                for message in messages {
                    log::debug!("Message has value {}", message.value);
                }
            }
            Some(Err(e)) => {
                errors_detected = errors_detected.saturating_add(1);
                log::error!("Received error! - {e:?}");
                log::error!("So far received {errors_detected} errors!");
            }
            _ => {
                log::error!("Got none on Cuj23SomeIpPayload observer");
            }
        }
    }
}
