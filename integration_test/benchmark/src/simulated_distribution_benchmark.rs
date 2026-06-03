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

use futures::stream::{Stream, StreamExt, select_all};
use sdv::status::SdvResult;
use std::collections::HashMap;
use std::pin::Pin;
use std::time::{Duration, Instant};
use tokio::time::{Duration as TokioDuration, timeout};

use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib;

use com_android_sdv_someip_benchmark_interface_rpc::Client;
use sdv_mw_rs_com_android_sdv_sample_someip_some_ip_benchmark::{
    ClientDescriptors, SubscriberDescriptors,
};

// Import the necessary types from the catalog
use someip_messages_catalog::simulated_distribution::{
    MixedFieldsHuge, MixedFieldsLarge, MixedFieldsMedium, MixedFieldsSmall,
    MultiplePrimitiveFields, SeveralPrimitiveFields, SinglePrimitiveField,
    StartSimulatedDistributionOutflowTestRequest,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)] // Ensure it has a u32 representation
enum SimulatedMessageId {
    SinglePrimitiveField = 1,
    SeveralPrimitiveFields = 2,
    MultiplePrimitiveFields = 3,
    MixedFieldsSmall = 4,
    MixedFieldsMedium = 5,
    MixedFieldsLarge = 6,
    MixedFieldsHuge = 7,
}

impl From<SimulatedMessageId> for u32 {
    fn from(id: SimulatedMessageId) -> u32 {
        id as u32
    }
}

impl TryFrom<u32> for SimulatedMessageId {
    type Error = anyhow::Error;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(SimulatedMessageId::SinglePrimitiveField),
            2 => Ok(SimulatedMessageId::SeveralPrimitiveFields),
            3 => Ok(SimulatedMessageId::MultiplePrimitiveFields),
            4 => Ok(SimulatedMessageId::MixedFieldsSmall),
            5 => Ok(SimulatedMessageId::MixedFieldsMedium),
            6 => Ok(SimulatedMessageId::MixedFieldsLarge),
            7 => Ok(SimulatedMessageId::MixedFieldsHuge),
            _ => anyhow::bail!("Unknown message ID: {}", value),
        }
    }
}

/// Trait for messages containing a sequential counter field.
trait HasCounter {
    /// Returns the value of the counter field.
    fn counter(&self) -> u64;
}

impl HasCounter for SinglePrimitiveField {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for SeveralPrimitiveFields {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for MultiplePrimitiveFields {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for MixedFieldsSmall {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for MixedFieldsMedium {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for MixedFieldsLarge {
    fn counter(&self) -> u64 {
        self.counter
    }
}

impl HasCounter for MixedFieldsHuge {
    fn counter(&self) -> u64 {
        self.counter
    }
}

type CounterStreamItem = (u32, SdvResult<Vec<u64>>);
type BoxedCounterStream = Pin<Box<dyn Stream<Item = CounterStreamItem> + Send>>;
type MergedObserverStream = futures::stream::SelectAll<BoxedCounterStream>;

// Define a timeout for the monitoring phase to prevent hangs.
const MONITORING_TIMEOUT: Duration = Duration::from_secs(60);

struct BenchmarkState {
    expected_counters: HashMap<u32, u64>,
    total_received: u32,
    start_time: Instant,
    first_message_time: Option<Duration>,
    last_message_time: Option<Duration>,
    errors_found: bool,
}

impl BenchmarkState {
    fn new(requested_ids: &[u32]) -> Self {
        BenchmarkState {
            expected_counters: requested_ids.iter().map(|&id| (id, 0)).collect(),
            total_received: 0,
            start_time: Instant::now(),
            first_message_time: None,
            last_message_time: None,
            errors_found: false,
        }
    }
}

/// Main entry point for simulated distribution benchmark
pub(crate) async fn benchmark_main(sdv_comms: SdvComms, message_count: u32) {
    let test_params = StartSimulatedDistributionOutflowTestRequest {
        message_count,
        message_id: vec![
            SimulatedMessageId::SinglePrimitiveField.into(),
            SimulatedMessageId::SeveralPrimitiveFields.into(),
            SimulatedMessageId::MultiplePrimitiveFields.into(),
            SimulatedMessageId::MixedFieldsSmall.into(),
            SimulatedMessageId::MixedFieldsMedium.into(),
            SimulatedMessageId::MixedFieldsLarge.into(),
            SimulatedMessageId::MixedFieldsHuge.into(),
        ],
        probability: vec![
            0.14, // ID 1 (SinglePrimitiveField) -> 0-10 bytes
            0.50, // ID 2 (SeveralPrimitiveFields) -> 10-100 bytes
            0.16, // ID 3 (MultiplePrimitiveFields) -> 10-100 bytes
            0.03, // ID 4 (MixedFieldsSmall) -> 100-1k bytes
            0.02, // ID 5 (MixedFieldsMedium) -> 100-1k bytes
            0.12, // ID 6 (MixedFieldsLarge) -> 1k-10k bytes
            0.03, // ID 7 (MixedFieldsHuge) -> 10k-100k bytes
        ],
        // The sum of probabilities is 1.0.
        // This distribution aims to match the target packet size percentages:
        // 0-10B: 14%, 10-100B: 66%, 100-1kB: 5%, 1k-10kB: 12%, 10k-100kB: 3%
        ..Default::default()
    };

    let requested_ids = test_params.message_id.clone();
    if requested_ids.is_empty() {
        log::warn!("No message IDs requested in test_params. Exiting.");
        return;
    }

    // Create the RPC client
    // This call will panic if the client cannot be created after retries, as per its definition.
    log::debug!("Creating SOME/IP benchmark client...");
    let client = crate::create_benchmark_client(
        &sdv_comms,
        ClientDescriptors::<Client>::BENCHMARK_INTERFACE,
    )
    .await;
    log::debug!("SOME/IP benchmark client created.");

    log::info!("Creating observers and waiting for required publishers...");

    let merged_observers = match create_and_merge_observers(&sdv_comms, &requested_ids).await {
        Ok(stream) => stream,
        Err(e) => {
            // Error messages (e.g. for timeouts) are logged within create_and_merge_observers
            // or its helpers. We log a general failure message here.
            log::error!(
                "Failed to initialize benchmark due to observer/publisher setup issue: {e:?}"
            );
            return;
        }
    };

    let total_expected_messages = test_params.message_count;

    log::info!(
        "Starting simulated distribution test. Expecting {total_expected_messages} total messages. Params: {test_params:?}",
    );
    // Start the test via RPC after we ready to receive messages
    if let Err(e) = client.StartSimulatedDistributionOutflowTest(&test_params).await {
        log::error!("Error starting RPC: {e:?}");
        return;
    }

    let final_state =
        monitor_publications(merged_observers, &requested_ids, total_expected_messages).await;

    log_benchmark_results(&requested_ids, total_expected_messages, &final_state);

    log::info!("Simulated distribution benchmark run finished.");
}

/// Generic helper to create a typed observer stream for a message type `M`.
async fn create_typed_observer_stream<M>(
    sdv_comms: &SdvComms,
    message_id: u32,
    descriptor: &clientlib::SubscriberDescriptor<M>, // Accept the specific variant as an argument
) -> anyhow::Result<BoxedCounterStream>
where
    M: protobuf::Message + HasCounter + Send + Sync + 'static,
{
    // The specific 'variant' is now passed in.
    let observer =
        clientlib::create_observer(sdv_comms, descriptor, &SubscribeOptions::default()).await?;

    let stream = observer.map(move |result| {
        let mapped_result = result.map(|message_vector| {
            message_vector.into_iter().map(|msg| msg.counter()).collect::<Vec<u64>>()
        });
        (message_id, mapped_result) // Item is (message_id, Result<Vec<counter>>)
    });
    Ok(Box::pin(stream)) // Box and pin for type erasure
}

/// Helper function to wait for a publisher with a timeout and then create an observer.
async fn wait_for_publisher_and_create_observer<M>(
    sdv_comms: &SdvComms,
    id: u32,
    descriptor: &clientlib::SubscriberDescriptor<M>,
    observer_streams: &mut Vec<BoxedCounterStream>,
) -> anyhow::Result<()>
where
    M: protobuf::Message + HasCounter + Send + Sync + std::fmt::Debug + 'static,
{
    const PUBLISHER_WAIT_TIMEOUT: TokioDuration = TokioDuration::from_secs(1);
    log::info!("Waiting for publisher for ID {} (Type: {})...", id, std::any::type_name::<M>());

    match timeout(
        PUBLISHER_WAIT_TIMEOUT,
        crate::wait_for_benchmark_publisher(sdv_comms, descriptor),
    )
    .await
    {
        Ok(_) => {
            // Successfully waited for publisher
            log::info!(
                "Publisher for ID {} (Type: {}) is available.",
                id,
                std::any::type_name::<M>()
            );
            // Proceed to create the observer stream
            let stream = create_typed_observer_stream::<M>(sdv_comms, id, descriptor).await?;
            observer_streams.push(stream);
            Ok(())
        }
        Err(_elapsed) => {
            // Timeout occurred
            log::error!(
                "Timeout ({:?}) waiting for publisher for ID {} (Type: {}). Terminating benchmark setup.",
                PUBLISHER_WAIT_TIMEOUT,
                id,
                std::any::type_name::<M>()
            );
            Err(anyhow::anyhow!("Timeout waiting for publisher for ID {}", id))
        }
    }
}

/// Creates observers for the requested message IDs and merges them into a single stream.
/// Waits for each corresponding publisher with a timeout before creating the observer.
async fn create_and_merge_observers(
    sdv_comms: &SdvComms,
    requested_ids: &[u32],
) -> anyhow::Result<MergedObserverStream> {
    let mut observer_streams: Vec<BoxedCounterStream> = Vec::with_capacity(requested_ids.len());

    for &id_u32 in requested_ids {
        let simulated_id = match SimulatedMessageId::try_from(id_u32) {
            Ok(id) => id,
            Err(_) => {
                log::warn!("Unknown message ID {id_u32} requested. Skipping observer creation.");
                continue;
            }
        };

        match simulated_id {
            SimulatedMessageId::SinglePrimitiveField => {
                wait_for_publisher_and_create_observer::<SinglePrimitiveField>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<SinglePrimitiveField>::SINGLE_PRIMITIVE_FIELD,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::SeveralPrimitiveFields => {
                wait_for_publisher_and_create_observer::<SeveralPrimitiveFields>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<SeveralPrimitiveFields>::SEVERAL_PRIMITIVE_FIELDS,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::MultiplePrimitiveFields => {
                wait_for_publisher_and_create_observer::<MultiplePrimitiveFields>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<MultiplePrimitiveFields>::MULTIPLE_PRIMITIVE_FIELDS,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::MixedFieldsSmall => {
                wait_for_publisher_and_create_observer::<MixedFieldsSmall>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<MixedFieldsSmall>::MIXED_FIELDS_SMALL,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::MixedFieldsMedium => {
                wait_for_publisher_and_create_observer::<MixedFieldsMedium>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<MixedFieldsMedium>::MIXED_FIELDS_MEDIUM,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::MixedFieldsLarge => {
                wait_for_publisher_and_create_observer::<MixedFieldsLarge>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<MixedFieldsLarge>::MIXED_FIELDS_LARGE,
                    &mut observer_streams,
                )
                .await
            }
            SimulatedMessageId::MixedFieldsHuge => {
                wait_for_publisher_and_create_observer::<MixedFieldsHuge>(
                    sdv_comms,
                    id_u32,
                    SubscriberDescriptors::<MixedFieldsHuge>::MIXED_FIELDS_HUGE,
                    &mut observer_streams,
                )
                .await
            }
        }?;
    }

    if observer_streams.is_empty() {
        anyhow::bail!("No observers were successfully created for the requested message IDs.");
    }

    Ok(select_all(observer_streams))
}

/// Monitors the merged stream of publications, tracking counters and timings.
async fn monitor_publications(
    mut merged_observers: MergedObserverStream,
    requested_ids: &[u32],
    total_expected_messages: u32,
) -> BenchmarkState {
    let mut state = BenchmarkState::new(requested_ids);

    log::info!("Starting monitoring loop...");
    loop {
        match timeout(MONITORING_TIMEOUT, merged_observers.next()).await {
            Ok(Some((message_id, result))) => {
                // Record time of the very first message received
                if state.first_message_time.is_none() {
                    state.first_message_time = Some(state.start_time.elapsed());
                }

                match result {
                    Ok(counter_values) => {
                        if !process_received_counters(message_id, &counter_values, &mut state) {
                            // Error occurred during processing (e.g., counter mismatch)
                            state.errors_found = true;
                            break; // Exit monitoring loop on error
                        }
                    }
                    Err(e) => {
                        log::error!(
                            "Observer error for ID {message_id}: {e:?}. Stopping monitoring."
                        );
                        state.errors_found = true;
                        break; // Exit monitoring loop on stream error
                    }
                }
            }
            Ok(None) => {
                log::warn!("An observer stream ended. Monitoring loop will exit.");
                break; // Exit monitoring loop
            }
            Err(_) => {
                log::error!(
                    "Monitoring timed out after {:?}. Received {}/{} messages.",
                    MONITORING_TIMEOUT,
                    state.total_received,
                    total_expected_messages
                );
                state.errors_found = true;
                break; // Exit monitoring loop
            }
        }

        // Exit outer loop if we received enough messages or encountered a fatal error
        if state.total_received >= total_expected_messages {
            log::info!("Received expected total number of messages ({}).", state.total_received);
            state.last_message_time = Some(state.start_time.elapsed());
            break;
        } else if state.errors_found {
            break;
        }
    } // End of monitoring loop

    state
}

/// Processes a batch of received counter values for a specific message ID.
/// Returns true if processing was successful, false if an error occurred.
fn process_received_counters(
    message_id: u32,
    counter_values: &[u64],
    state: &mut BenchmarkState,
) -> bool {
    if counter_values.is_empty() {
        log::trace!("Received empty batch for ID {message_id}");
        return true; // Not an error, just continue
    }

    let Some(current_expected) = state.expected_counters.get_mut(&message_id) else {
        log::error!("Received message for unexpected ID {message_id}!");
        state.errors_found = true;
        return false; // Indicate error
    };

    for &received_counter in counter_values {
        if received_counter != *current_expected {
            log::error!(
                "Counter mismatch for ID {}: Expected {}, Got {}!",
                message_id,
                *current_expected,
                received_counter
            );
            state.errors_found = true;
            return false;
        }

        *current_expected += 1;
        state.total_received += 1;
    }
    true // Indicate success
}

/// Logs the final results of the benchmark.
fn log_benchmark_results(
    requested_ids: &[u32],
    total_expected_messages: u32,
    state: &BenchmarkState,
) {
    let total_duration = state.start_time.elapsed();

    log::info!("--- Simulated Distribution Benchmark Results ---");
    log::info!("Requested Message IDs: {requested_ids:?}");
    log::info!("Total Expected Messages: {total_expected_messages}");
    log::info!("Total Received Messages: {}", state.total_received);
    if let Some(first) = state.first_message_time {
        log::info!("Time to First Message: {first:?}");
    } else {
        log::info!("Time to First Message: N/A (No messages received)");
    }
    log::info!("Total Monitoring Duration: {total_duration:?}");
    // Removed logging of per-ID counts as it's no longer tracked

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
