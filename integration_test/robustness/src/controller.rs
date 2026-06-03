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

use log::{error, info, warn};
use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use sdv_mw_rs_com_android_sdv_sample_someip_robustness_checker::SubscriberDescriptors;

use someip_messages_catalog::foo_message::FooMessage;
use someip_messages_catalog::robustness::RobustnessRequest;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use tokio::time::{Duration, Interval};

#[async_trait::async_trait]
pub(crate) trait ITestController: Send + Sync {
    fn get_test_timeout(&self) -> Duration;

    fn get_polling_interval(&self) -> Interval;

    fn is_test_ended(&self) -> bool;

    fn is_test_passed(&self) -> bool;

    fn on_availability_received(&self, availability: Option<sdv::mw::Availability>);

    async fn create_registration_event_stream(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<Box<dyn futures::Stream<Item = sdv::mw::Availability> + Send>>,
    >;

    async fn create_observer(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<
            Box<dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<FooMessage>>> + Send>,
        >,
    >;

    async fn create_subscriber(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<sdv::mw::Subscriber<FooMessage>>;

    fn on_dt_messages_received(&self, messages: sdv::status::SdvResult<Vec<FooMessage>>);

    fn on_rpc_request_received(&self, request: &RobustnessRequest);
}

pub(crate) fn create_test_controller(checker_cuj: u32) -> Arc<dyn ITestController> {
    match checker_cuj {
        30 | 31 => Arc::new(SomeIpTestController::new()),
        33 => Arc::new(SomeIpRpcTestController::new()),
        _ => {
            warn!("Unknown value for test controller property, using default test controller");
            Arc::new(SomeIpTestController::new())
        }
    }
}

pub(crate) struct SomeIpTestController {
    publisher_toggles: AtomicU32,
    last_publisher_status: Mutex<sdv::mw::Availability>,
    next_expected_number: AtomicU32,
    all_expected_messages_received: AtomicBool,
    test_ended: AtomicBool,
}

impl SomeIpTestController {
    const DESCRIPTOR: &clientlib::SubscriberDescriptor<FooMessage> =
        SubscriberDescriptors::<FooMessage>::SOMEIP;

    pub(crate) fn new() -> Self {
        Self {
            publisher_toggles: AtomicU32::new(0),
            last_publisher_status: Mutex::new(sdv::mw::Availability::Unavailable),
            next_expected_number: AtomicU32::new(0),
            all_expected_messages_received: AtomicBool::new(false),
            test_ended: AtomicBool::new(false),
        }
    }
}

#[async_trait::async_trait]
impl ITestController for SomeIpTestController {
    fn get_test_timeout(&self) -> Duration {
        const TEST_TIMEOUT: Duration = Duration::from_secs(300);
        TEST_TIMEOUT
    }

    fn get_polling_interval(&self) -> Interval {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(50));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval
    }

    fn is_test_ended(&self) -> bool {
        self.test_ended.load(Ordering::Acquire)
    }

    fn is_test_passed(&self) -> bool {
        self.all_expected_messages_received.load(Ordering::Acquire)
            && self.publisher_toggles.load(Ordering::Acquire) >= 100
    }

    fn on_availability_received(&self, availability: Option<sdv::mw::Availability>) {
        let mut last_publisher_status =
            self.last_publisher_status.lock().expect("Unable to acquire lock");
        match availability {
            Some(sdv::mw::Availability::Available) => {
                if *last_publisher_status == sdv::mw::Availability::Unavailable {
                    self.publisher_toggles.fetch_add(1, Ordering::AcqRel);
                } else {
                    warn!("Received 2 availability events in a row with status AVAILABLE");
                }
                *last_publisher_status = sdv::mw::Availability::Available;
            }
            Some(sdv::mw::Availability::Unavailable) => {
                *last_publisher_status = sdv::mw::Availability::Unavailable;
            }
            None => {
                error!("Availability stream closed unexpectedly!");
                self.test_ended.store(true, Ordering::Release);
            }
        }
    }

    fn on_dt_messages_received(&self, messages: sdv::status::SdvResult<Vec<FooMessage>>) {
        const LAST_EXPECTED_NUMBER: u32 = 999;
        match messages {
            Ok(received_messages) => {
                for message in received_messages {
                    info!("Received message {}", message.value);
                    if message.value != self.next_expected_number.load(Ordering::Acquire) {
                        error!(
                            "Expected to receive {}, instead got {}",
                            self.next_expected_number.load(Ordering::Acquire),
                            message.value
                        );
                        self.test_ended.store(true, Ordering::Release);
                    } else {
                        self.next_expected_number.fetch_add(1, Ordering::AcqRel);
                        if message.value == LAST_EXPECTED_NUMBER {
                            self.all_expected_messages_received.store(true, Ordering::Release);
                            self.test_ended.store(true, Ordering::Release);
                        }
                    }
                }
            }
            Err(e) => {
                error!("Error reading FooMessage: {:?}", e);
            }
        }
    }

    async fn create_registration_event_stream(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<Box<dyn futures::Stream<Item = sdv::mw::Availability> + Send>>,
    > {
        let registration_event_stream =
            clientlib::create_registration_event_stream(sdv_comms, Self::DESCRIPTOR).await;
        if registration_event_stream.is_err() {
            error!("Failed to create registration event stream");
            self.test_ended.store(true, Ordering::Release);
        }
        registration_event_stream
    }

    async fn create_observer(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<
            Box<dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<FooMessage>>> + Send>,
        >,
    > {
        const RETRY_INTERVAL_MS: u64 = 100;

        let mut robustness_message_observer = clientlib::create_observer(
            sdv_comms,
            Self::DESCRIPTOR,
            &SubscribeOptions::builder()
                .read_on_subscribe(true)
                .build()
                .expect("Subscribe optons should be created"),
        )
        .await;

        while let Err(e) = robustness_message_observer {
            error!("Failed to create observer - {e:?}");
            info!("Retrying in {RETRY_INTERVAL_MS} ms");

            tokio::time::sleep(tokio::time::Duration::from_millis(RETRY_INTERVAL_MS)).await;

            robustness_message_observer = clientlib::create_observer(
                sdv_comms,
                Self::DESCRIPTOR,
                &SubscribeOptions::builder()
                    .read_on_subscribe(true)
                    .build()
                    .expect("Subscribe optons should be created"),
            )
            .await;
        }
        robustness_message_observer
    }

    async fn create_subscriber(
        &self,
        sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<sdv::mw::Subscriber<FooMessage>> {
        const RETRY_INTERVAL_MS: u64 = 50;

        let mut robustness_message_subscriber = clientlib::create_subscriber(
            sdv_comms,
            Self::DESCRIPTOR,
            &SubscribeOptions::builder()
                .read_on_subscribe(true)
                .build()
                .expect("Subscribe optons should be created"),
        )
        .await;
        while let Err(e) = robustness_message_subscriber {
            error!("Failed to create susbcriber - {e:?}");
            info!("Retrying in {RETRY_INTERVAL_MS} ms");

            tokio::time::sleep(tokio::time::Duration::from_millis(RETRY_INTERVAL_MS)).await;

            robustness_message_subscriber = clientlib::create_subscriber(
                sdv_comms,
                Self::DESCRIPTOR,
                &SubscribeOptions::builder()
                    .read_on_subscribe(true)
                    .build()
                    .expect("Subscribe optons should be created"),
            )
            .await;
        }
        robustness_message_subscriber
    }

    fn on_rpc_request_received(&self, _request: &RobustnessRequest) {
        unimplemented!()
    }
}

struct SomeIpRpcTestController {
    test_ended: AtomicBool,
    test_passed: AtomicBool,
}

impl SomeIpRpcTestController {
    pub(crate) fn new() -> Self {
        Self { test_ended: AtomicBool::new(false), test_passed: AtomicBool::new(false) }
    }
}

#[async_trait::async_trait]
impl ITestController for SomeIpRpcTestController {
    fn get_test_timeout(&self) -> Duration {
        // Client should be able to detect server start within this period
        const TEST_TIMEOUT: Duration = Duration::from_secs(10);
        TEST_TIMEOUT
    }

    fn get_polling_interval(&self) -> Interval {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(50));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval
    }

    fn is_test_ended(&self) -> bool {
        self.test_ended.load(Ordering::Acquire)
    }

    fn is_test_passed(&self) -> bool {
        self.test_passed.load(Ordering::Acquire)
    }

    fn on_availability_received(&self, _availability: Option<sdv::mw::Availability>) {
        unimplemented!()
    }

    async fn create_registration_event_stream(
        &self,
        _sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<Box<dyn futures::Stream<Item = sdv::mw::Availability> + Send>>,
    > {
        Err(SdvStatus::new(SdvStatusCode::Unimplemented))
    }

    async fn create_observer(
        &self,
        _sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<
        std::pin::Pin<
            Box<dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<FooMessage>>> + Send>,
        >,
    > {
        Err(SdvStatus::new(SdvStatusCode::Unimplemented))
    }

    async fn create_subscriber(
        &self,
        _sdv_comms: &SdvComms,
    ) -> sdv::status::SdvResult<sdv::mw::Subscriber<FooMessage>> {
        Err(SdvStatus::new(SdvStatusCode::Unimplemented))
    }

    fn on_dt_messages_received(&self, _messages: sdv::status::SdvResult<Vec<FooMessage>>) {
        unimplemented!()
    }

    fn on_rpc_request_received(&self, _request: &RobustnessRequest) {
        self.test_passed.store(true, Ordering::Release);
        self.test_ended.store(true, Ordering::Release);
    }
}
