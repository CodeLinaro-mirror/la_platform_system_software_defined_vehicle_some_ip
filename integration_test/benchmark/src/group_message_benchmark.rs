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

use futures::stream::StreamExt;
use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib;
use sdv::status::SdvResult;

use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::time::timeout;

use com_android_sdv_someip_benchmark_interface_rpc::Client;
use sdv_mw_rs_com_android_sdv_sample_someip_some_ip_benchmark::{
    ClientDescriptors, SubscriberDescriptors,
};
use someip_messages_catalog::group_message::{
    CombinedWheelMessage, StartGroupMessageBenchmarkRequest, WheelDirectionTimestamped,
    WheelSpeedTimestamped, WheelTopTimestamped,
};

const MONITORING_TIMEOUT: Duration = Duration::from_secs(60);

struct BenchmarkState {
    total_received: u32,
    start_time: Instant,
    first_message_time: Option<Duration>,
    last_message_time: Option<Duration>,
    errors_found: bool,
}

impl BenchmarkState {
    fn new() -> Self {
        BenchmarkState {
            total_received: 0,
            start_time: Instant::now(),
            first_message_time: None,
            last_message_time: None,
            errors_found: false,
        }
    }
}

async fn setup_combined_message_observer(sdv_comms: &SdvComms, tx: mpsc::Sender<SdvResult<u32>>) {
    let observer = clientlib::create_observer(
        sdv_comms,
        SubscriberDescriptors::<CombinedWheelMessage>::COMBINED_WHEEL_MESSAGE,
        &SubscribeOptions::default(),
    )
    .await
    .expect("Unable to create observer");
    tokio::spawn(async move {
        observer
            .for_each(|result| async {
                let items: Vec<SdvResult<u32>> = match result {
                    Ok(messages) => {
                        messages.into_iter().map(|msg| Ok(msg.wheelDirectionFRTimestamp)).collect()
                    }
                    Err(e) => vec![Err(e)],
                };
                for item in items {
                    if tx.send(item).await.is_err() {
                        log::error!("Failed to send message on channel");
                        break;
                    }
                }
            })
            .await;
    });
}

async fn setup_group_message_observers(sdv_comms: &SdvComms, tx: mpsc::Sender<SdvResult<u32>>) {
    for descriptor in SubscriberDescriptors::<WheelDirectionTimestamped>::ALL_VARIANTS {
        let observer =
            clientlib::create_observer(sdv_comms, *descriptor, &SubscribeOptions::default())
                .await
                .expect("Unable to create observer");
        let tx_clone = tx.clone();
        tokio::spawn(async move {
            observer
                .for_each(|result| async {
                    let items: Vec<SdvResult<u32>> = match result {
                        Ok(messages) => messages.into_iter().map(|msg| Ok(msg.timestamp)).collect(),
                        Err(e) => vec![Err(e)],
                    };
                    for item in items {
                        if tx_clone.send(item).await.is_err() {
                            log::error!("Failed to send message on channel");
                            break;
                        }
                    }
                })
                .await;
        });
    }

    for descriptor in SubscriberDescriptors::<WheelSpeedTimestamped>::ALL_VARIANTS {
        let observer =
            clientlib::create_observer(sdv_comms, *descriptor, &SubscribeOptions::default())
                .await
                .expect("Unable to create observer");
        let tx_clone = tx.clone();
        tokio::spawn(async move {
            observer
                .for_each(|result| async {
                    let items: Vec<SdvResult<u32>> = match result {
                        Ok(messages) => messages.into_iter().map(|msg| Ok(msg.timestamp)).collect(),
                        Err(e) => vec![Err(e)],
                    };
                    for item in items {
                        if tx_clone.send(item).await.is_err() {
                            log::error!("Failed to send message on channel");
                            break;
                        }
                    }
                })
                .await;
        });
    }

    for descriptor in SubscriberDescriptors::<WheelTopTimestamped>::ALL_VARIANTS {
        let observer =
            clientlib::create_observer(sdv_comms, *descriptor, &SubscribeOptions::default())
                .await
                .expect("Unable to create observer");
        let tx_clone = tx.clone();
        tokio::spawn(async move {
            observer
                .for_each(|result| async {
                    let items: Vec<SdvResult<u32>> = match result {
                        Ok(messages) => messages.into_iter().map(|msg| Ok(msg.timestamp)).collect(),
                        Err(e) => vec![Err(e)],
                    };
                    for item in items {
                        if tx_clone.send(item).await.is_err() {
                            log::error!("Failed to send message on channel");
                            break;
                        }
                    }
                })
                .await;
        });
    }
}

async fn setup_observers(
    sdv_comms: &SdvComms,
    use_group_message: bool,
    msg_per_burst: u32,
    tx: mpsc::Sender<SdvResult<u32>>,
) -> u32 {
    if use_group_message {
        setup_group_message_observers(sdv_comms, tx).await;
        const NUM_PROTO_MESSAGES: u32 = 12;
        msg_per_burst * NUM_PROTO_MESSAGES
    } else {
        setup_combined_message_observer(sdv_comms, tx).await;
        msg_per_burst
    }
}

async fn run_and_monitor_benchmark(
    mut rx: mpsc::Receiver<SdvResult<u32>>,
    total_messages_to_receive: u32,
) -> BenchmarkState {
    let mut state = BenchmarkState::new();

    for _ in 0..total_messages_to_receive {
        match timeout(MONITORING_TIMEOUT, rx.recv()).await {
            Ok(Some(Ok(_timestamp))) => {
                if state.first_message_time.is_none() {
                    state.first_message_time = Some(state.start_time.elapsed());
                }
                state.total_received += 1;
            }
            Ok(Some(Err(e))) => {
                log::error!("Observer error: {e:?}. Stopping monitoring.");
                state.errors_found = true;
                break;
            }
            Ok(None) => {
                log::warn!("An observer stream ended. Monitoring loop will exit.");
                break;
            }
            Err(_) => {
                log::error!(
                    "Monitoring timed out after {:?}. Received {}/{} messages.",
                    MONITORING_TIMEOUT,
                    state.total_received,
                    total_messages_to_receive
                );
                state.errors_found = true;
                break;
            }
        }
    }
    state.last_message_time = Some(state.start_time.elapsed());
    state
}

/// Main entry point for group message benchmark
pub(crate) async fn benchmark_main(
    sdv_comms: SdvComms,
    msg_per_burst: u32,
    use_group_message: bool,
) {
    let client_descriptor = ClientDescriptors::<Client>::BENCHMARK_INTERFACE;
    let client = crate::create_benchmark_client(&sdv_comms, client_descriptor).await;
    let (tx, rx) = mpsc::channel::<SdvResult<u32>>(128);

    let total_messages_to_receive =
        setup_observers(&sdv_comms, use_group_message, msg_per_burst, tx).await;

    let test_params = StartGroupMessageBenchmarkRequest {
        message_count: msg_per_burst,
        use_group_message,
        ..Default::default()
    };

    if let Err(e) = client.StartGroupMessageBenchmark(&test_params).await {
        log::error!("Error starting SOME/IP benchmark service, RPC returned {e:?}");
        return;
    }

    let state = run_and_monitor_benchmark(rx, total_messages_to_receive).await;

    log_benchmark_results(total_messages_to_receive, &state);
}

/// Logs the final results of the benchmark.
fn log_benchmark_results(total_expected_messages: u32, state: &BenchmarkState) {
    let total_duration = state.start_time.elapsed();

    log::info!("--- Group Message Benchmark Results ---");
    log::info!("Total Expected Messages: {total_expected_messages}");
    log::info!("Total Received Messages: {}", state.total_received);
    if let Some(first) = state.first_message_time {
        log::info!("Time to First Message: {first:?}");
    } else {
        log::info!("Time to First Message: N/A (No messages received)");
    }
    log::info!("Total Monitoring Duration: {total_duration:?}");

    if state.errors_found {
        log::warn!("Result: FAILED (Errors encountered during monitoring)");
    } else if let Some(last_message_time) = state.last_message_time {
        log::info!("Result: PASSED");
        log::info!(
            "Finished test - messages received = {}, in {:?}",
            state.total_received,
            last_message_time
        );
    } else {
        log::warn!("Result: FAILED (Did not receive all expected messages)");
    }
    log::info!("-------------------------------------------------");
}
