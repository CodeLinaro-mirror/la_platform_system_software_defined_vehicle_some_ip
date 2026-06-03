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

use tokio::time::Duration;

use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib;

use com_android_sdv_someip_benchmark_interface_rpc::Client;
use sdv_mw_rs_com_android_sdv_sample_someip_some_ip_benchmark::{
    ClientDescriptors, SubscriberDescriptors,
};
use someip_messages_catalog::simple_message::{RawBytesPayload, StartSimpleOutflowTestRequest};

/// Main entry point for simple benchmark
pub(crate) async fn benchmark_main(
    sdv_comms: SdvComms,
    interval_ms: u32,
    payload_sizes: Vec<usize>,
    msg_per_burst: u32,
    num_bursts: u32,
) {
    let subscription_descriptor = SubscriberDescriptors::<RawBytesPayload>::RAW_BYTES_PAYLOAD;
    crate::wait_for_benchmark_publisher(&sdv_comms, subscription_descriptor).await;
    log::debug!("SOME/IP simple benchmark publisher is registered!");

    const PUBLISH_VALUE: u8 = 42;
    let mut durations_by_size = Vec::new();

    let message_bursts = vec![num_bursts];

    let client_descriptor = ClientDescriptors::<Client>::BENCHMARK_INTERFACE;
    let client = crate::create_benchmark_client(&sdv_comms, client_descriptor).await;
    let mut payload_observer = clientlib::create_observer(
        &sdv_comms,
        subscription_descriptor,
        &SubscribeOptions::default(),
    )
    .await
    .expect("Unable to create observer");

    for payload_size in &payload_sizes {
        let mut durations = Vec::new();
        for num_bursts in &message_bursts {
            let num_bursts = *num_bursts;
            let test_payload = RawBytesPayload {
                payload: vec![PUBLISH_VALUE; *payload_size],
                ..Default::default()
            };

            let test_params = StartSimpleOutflowTestRequest {
                interval_ms,
                num_bursts,
                msg_per_burst,
                benchmark_payload: Some(test_payload).into(),
                ..Default::default()
            };

            if let Err(e) = client.StartSimpleOutflowTest(&test_params).await {
                log::error!("Error starting SOME/IP benchmark service, RPC returned {e:?}");
                return;
            } else {
                let reference_message = RawBytesPayload {
                    payload: vec![PUBLISH_VALUE; *payload_size],
                    ..Default::default()
                };
                let num_messages = num_bursts * msg_per_burst;
                let test_result = crate::monitor_publication(
                    &mut payload_observer,
                    num_messages,
                    reference_message,
                )
                .await;
                durations.push(test_result);
            }
            // pause for a second between tests
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        durations_by_size.push(durations);
    }
    log_results(payload_sizes, message_bursts, msg_per_burst, durations_by_size);
}

fn log_results(
    payload_sizes: Vec<usize>,
    messages: Vec<u32>,
    msg_per_burst: u32,
    durations_by_size: Vec<Vec<anyhow::Result<(Duration, Duration)>>>,
) {
    for (i, payload_size) in payload_sizes.into_iter().enumerate() {
        log::info!("Payload size = {payload_size}");
        for (j, num_bursts) in messages.clone().into_iter().enumerate() {
            let num_messages = msg_per_burst * num_bursts;
            match &durations_by_size[i][j] {
                Ok((total_duration, first_message_duration)) => {
                    log::info!(
                        "Number of messages: {num_messages} - ({total_duration:?}/{first_message_duration:?})"
                    );
                }
                Err(err) => {
                    log::info!("Number of messages: {num_messages} - {err}");
                }
            }
        }
    }
}
