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
//!  SOME/IP benchmark service bundle.

mod complex_benchmark;
mod group_message_benchmark;
mod simple_benchmark;
mod simulated_distribution_benchmark;

use futures::StreamExt;
use log::warn;
use tokio_util::sync::CancellationToken;

use com_android_sdv_someip_benchmark_interface_rpc::Client;

use sdv::mw::ClientOptions;
use sdv::mw::SdvComms;
use sdv::mw::clientlib;

use anyhow::bail;
use tokio::time::Duration;

const BENCHMARK_MODE_PROP: &str = "persist.com.android.sdv.sample.someip.benchmark_mode";
const INTERVAL_PROP: &str = "persist.com.android.sdv.sample.someip.benchmark_interval";
const MSG_PER_BURST_PROP: &str = "persist.com.android.sdv.sample.someip.benchmark_msg_per_burst";
const NUM_BURST_PROP: &str = "persist.com.android.sdv.sample.someip.benchmark_num_burst";
const MSG_SIZES_PROP: &str = "persist.com.android.sdv.sample.someip.message_sizes";
const USE_GROUP_MESSAGE_PROP: &str = "persist.com.android.sdv.sample.someip.use_group_message";

const DEFAULT_INTERVAL: u32 = 0;
const DEFAULT_NUM_BURSTS: u32 = 500;
const DEFAULT_MSG_PER_BURST: u32 = 1;
const DEFAULT_MSG_SIZES: [usize; 1] = [1000];

#[derive(Debug, Clone, Copy)]
enum BenchmarkMode {
    Simple = 0,
    Complex = 1,
    SimulatedDistribution = 2,
    GroupMessage = 3,
}

impl From<u32> for BenchmarkMode {
    fn from(v: u32) -> Self {
        match v {
            x if x == BenchmarkMode::Simple as u32 => BenchmarkMode::Simple,
            x if x == BenchmarkMode::Complex as u32 => BenchmarkMode::Complex,
            x if x == BenchmarkMode::SimulatedDistribution as u32 => {
                BenchmarkMode::SimulatedDistribution
            }
            x if x == BenchmarkMode::GroupMessage as u32 => BenchmarkMode::GroupMessage,
            x => {
                log::warn!("Unknown value {x} set for BenchmarkMode, using default simple mode");
                BenchmarkMode::Simple
            }
        }
    }
}

struct BenchmarkTestServiceBundle {
    context: ContextRef,
    cancellation_token: CancellationToken,
}

sdv::lifecycle::register_service_bundle!(BenchmarkTestServiceBundle);

impl ServiceBundle for BenchmarkTestServiceBundle {
    fn new(context: ContextRef) -> Self {
        sdv_tracing::init_tracing();
        log::debug!("Creating {}.", context.get_self_fqin());
        let cancellation_token = CancellationToken::new();

        Self { context, cancellation_token }
    }

    fn on_start(&mut self) {
        log::debug!("Starting {}.", self.context.get_self_fqin());

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .enable_io()
            .build()
            .expect("Failed to start the tokio runtime!");

        let context = self.context;
        let cancellation_token = self.cancellation_token.clone();

        let benchmark_mode = get_benchmark_mode();
        let interval_ms = get_interval_ms();
        let payload_sizes = get_message_sizes();
        let msg_per_burst = get_message_burst();
        let num_bursts = get_num_burst();

        let _ = std::thread::spawn(move || {
            runtime.block_on(async move {
                let sdv_comms = SdvComms { context };

                tokio::select! {
                    _ = execute_benchmark_test(sdv_comms, benchmark_mode, interval_ms, payload_sizes, msg_per_burst, num_bursts) => (),
                    _ = cancellation_token.cancelled() => (),
                }
                log::debug!("Stopped execution of bundle {}.", context.get_self_fqin());
            });
            drop(runtime);
        });
    }

    fn on_stop(&mut self) {
        self.cancellation_token.cancel();
        log::debug!("Stopping {}.", self.context.get_self_fqin());
    }
}

async fn execute_benchmark_test(
    sdv_comms: SdvComms,
    benchmark_mode: BenchmarkMode,
    interval_ms: u32,
    payload_sizes: Vec<usize>,
    msg_per_burst: u32,
    num_bursts: u32,
) {
    match benchmark_mode {
        BenchmarkMode::Simple => {
            simple_benchmark::benchmark_main(
                sdv_comms,
                interval_ms,
                payload_sizes,
                msg_per_burst,
                num_bursts,
            )
            .await
        }
        BenchmarkMode::Complex => {
            complex_benchmark::benchmark_main(sdv_comms, interval_ms, msg_per_burst, num_bursts)
                .await
        }
        BenchmarkMode::SimulatedDistribution => {
            if num_bursts != 1 {
                warn!(
                    "SimulatedDistribution mode does not support multiple bursts\
                    num_bursts = {num_bursts}, interval_ms = {interval_ms} sys props have no effect"
                )
            }
            simulated_distribution_benchmark::benchmark_main(sdv_comms, msg_per_burst).await
        }
        BenchmarkMode::GroupMessage => {
            if interval_ms != 0 || !payload_sizes.is_empty() || num_bursts != 0 {
                warn!("GroupMessage mode only uses msg_per_burst property. Others are ignored.")
            }
            let use_group_message = get_use_group_message();
            group_message_benchmark::benchmark_main(sdv_comms, msg_per_burst, use_group_message)
                .await
        }
    }
}

async fn wait_for_benchmark_publisher<T: protobuf::Message + std::fmt::Debug>(
    sdv_comms: &SdvComms,
    descriptor: &clientlib::SubscriberDescriptor<T>,
) {
    let mut registration_event_stream =
        clientlib::create_registration_event_stream(sdv_comms, descriptor)
            .await
            .expect("Availability event stream should be created");

    log::debug!("Waiting for SOME/IP benchmark publisher");
    loop {
        if let Some(sdv::mw::Availability::Available) = registration_event_stream.next().await {
            break;
        } else {
            log::debug!("Received a change in publication availablility, not started yet");
        }
    }
}

async fn create_benchmark_client(
    sdv_comms: &SdvComms,
    client_descriptor: &clientlib::ClientDescriptor<Client>,
) -> Client {
    for _ in 0..3 {
        if let Ok(client) = clientlib::create_rpc_client(
            sdv_comms,
            client_descriptor,
            ClientOptions::builder().timeout_in_sec(3).build().expect("invalid ClientOptions"),
        )
        .await
        {
            return client;
        } else {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    panic!("Unable to create client for SOME/IP benchmark interface")
}

fn get_benchmark_mode() -> BenchmarkMode {
    let value = match rustutils::android::system_properties::read(BENCHMARK_MODE_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                log::error!("Error while parsing property {BENCHMARK_MODE_PROP} - {e:?}");
                log::warn!("Using default mode");
                0
            }
        },
        _ => {
            log::warn!("Property {BENCHMARK_MODE_PROP} not set, using default mode");
            0
        }
    };
    BenchmarkMode::try_from(value).unwrap_or(BenchmarkMode::Simple)
}

async fn monitor_publication<M: ::protobuf::Message + std::fmt::Debug>(
    payload_observer: &mut std::pin::Pin<
        Box<dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<M>>> + Send>,
    >,
    num_messages: u32,
    reference_message: M,
) -> anyhow::Result<(Duration, Duration)> {
    let mut messages_received: u32 = 0;

    use std::time::Instant;
    let now = Instant::now();
    let mut first_batch_received = false;
    let mut time_till_first_batch = Duration::new(0, 0);
    let mut num_messages_per_batch = Vec::with_capacity(500);
    while num_messages == 0 || (messages_received != num_messages) {
        match payload_observer.next().await {
            Some(Ok(messages)) => {
                if !first_batch_received && !messages.is_empty() {
                    first_batch_received = true;
                    time_till_first_batch = now.elapsed();
                }
                num_messages_per_batch.push(messages.len());
                messages_received =
                    messages_received.saturating_add(messages.len().try_into().unwrap_or(u32::MAX));

                if !messages.is_empty() && messages[0] != reference_message {
                    log::warn!("Received payload does not match expected payload!")
                }
            }
            Some(Err(e)) => {
                bail!("Received error! - {e:?}");
            }
            None => {
                bail!("Got none observer");
            }
        }
    }
    let total_elapsed = now.elapsed();
    log::info!("Finished test - messages received = {messages_received}, in {total_elapsed:?}");
    log::info!("Number of batches received = {}", num_messages_per_batch.len());
    log::info!("Time to First Batch: {time_till_first_batch:?}");
    log::info!("Message batches = {num_messages_per_batch:?}");
    Ok((total_elapsed, time_till_first_batch))
}

fn get_interval_ms() -> u32 {
    match rustutils::android::system_properties::read(INTERVAL_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                log::error!("Error while parsing property {INTERVAL_PROP} - {e:?}");
                log::warn!("Using default interval of {DEFAULT_INTERVAL} ms");
                DEFAULT_INTERVAL
            }
        },
        _ => {
            log::warn!("Property {INTERVAL_PROP} not set, using default interval of 0 ms");
            DEFAULT_INTERVAL
        }
    }
}

fn get_message_burst() -> u32 {
    match rustutils::android::system_properties::read(MSG_PER_BURST_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                log::error!("Error while parsing property {MSG_PER_BURST_PROP} - {e:?}");
                log::warn!("Using default number of {DEFAULT_MSG_PER_BURST} message per burst");
                DEFAULT_MSG_PER_BURST
            }
        },
        _ => {
            log::warn!(
                "Property {MSG_PER_BURST_PROP} not set, using default number of {DEFAULT_MSG_PER_BURST} message per burst"
            );
            1
        }
    }
}

fn get_num_burst() -> u32 {
    match rustutils::android::system_properties::read(NUM_BURST_PROP) {
        Ok(Some(string_property)) => match string_property.parse::<u32>() {
            Ok(num) => num,
            Err(e) => {
                log::error!("Error while parsing property {NUM_BURST_PROP} - {e:?}");
                log::warn!("Using default number of {DEFAULT_NUM_BURSTS} message bursts");
                DEFAULT_NUM_BURSTS
            }
        },
        _ => {
            log::warn!(
                "Property {NUM_BURST_PROP} not set, using default number of {DEFAULT_NUM_BURSTS} message bursts"
            );
            DEFAULT_NUM_BURSTS
        }
    }
}

fn get_message_sizes() -> Vec<usize> {
    match rustutils::android::system_properties::read(MSG_SIZES_PROP) {
        Ok(Some(string_property)) => {
            let mut message_sizes = Vec::new();
            for size in string_property.split(',') {
                if let Ok(size) = size.parse::<usize>() {
                    message_sizes.push(size);
                }
            }
            message_sizes
        }
        _ => {
            log::warn!(
                "Property {MSG_SIZES_PROP} not set, using default message sizes: {DEFAULT_MSG_SIZES:?}"
            );
            DEFAULT_MSG_SIZES.to_vec()
        }
    }
}

fn get_use_group_message() -> bool {
    match rustutils::android::system_properties::read(USE_GROUP_MESSAGE_PROP) {
        Ok(Some(string_property)) => {
            matches!(string_property.to_lowercase().as_str(), "true" | "1")
        }
        _ => {
            log::warn!("Property {USE_GROUP_MESSAGE_PROP} not set, using default of true");
            true
        }
    }
}
