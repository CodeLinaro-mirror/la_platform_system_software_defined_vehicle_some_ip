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
//!  Robustness checker sample client with data tunnel.

mod controller;
mod test_properties;

use com_android_sdv_someip_robustness_server_rpc::Interface as RobustnessServer;
use log::{error, info};
use sdv::mw::SdvComms;
use sdv_mw_rs_com_android_sdv_sample_someip_robustness_checker::RobustnessChecker;
use someip_messages_catalog::foo_message::FooMessage;
use someip_messages_catalog::robustness::{
    RobustnessMessage, RobustnessRequest, RobustnessResponse,
};

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;
use tokio::sync::Notify;
use tokio_stream::{StreamExt, StreamMap, StreamNotifyClose};
use tokio_util::sync::CancellationToken;

use crate::{
    controller::ITestController,
    test_properties::{CheckerMode, get_checker_controller, get_checker_mode},
};

//static LOG_TAG: &str = "robustness_checker";

struct RobustnessCheckerServiceBundle {
    context: ContextRef,
    cancellation_token: Option<CancellationToken>,
    execution_thread: Option<JoinHandle<()>>,
}

sdv::lifecycle::register_service_bundle!(RobustnessCheckerServiceBundle);

impl ServiceBundle for RobustnessCheckerServiceBundle {
    fn new(context: ContextRef) -> Self {
        //sdv_log::init_logger(LOG_TAG).expect("Unable to create log tag");
        info!("Creating {}.", context.get_self_fqin());

        Self { context, cancellation_token: None, execution_thread: None }
    }

    fn on_start(&mut self) {
        info!("Starting {}.", self.context.get_self_fqin());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .enable_io()
            .build()
            .expect("Failed to start the tokio runtime!");

        let context = self.context;
        let cancellation_token = CancellationToken::new();
        self.cancellation_token = Some(cancellation_token.clone());

        self.execution_thread = Some(std::thread::spawn(move || {
            runtime.block_on(async move {
                let sdv_comms = SdvComms { context };

                tokio::select! {
                    _ = execute_robustness_check(sdv_comms, get_checker_mode(), get_checker_controller()) => (),
                    _ = cancellation_token.cancelled() => (),
                }
                info!("Stopped execution of bundle {}.", context.get_self_fqin());
            });
            drop(runtime);
        }));
    }

    fn on_stop(&mut self) {
        info!("Stopping {}.", self.context.get_self_fqin());
        if let Some(token) = self.cancellation_token.take() {
            token.cancel();
        }
        self.execution_thread.take().map(JoinHandle::join);
    }
}

async fn execute_robustness_check(
    sdv_comms: SdvComms,
    mode: CheckerMode,
    test_controller: Arc<dyn ITestController>,
) {
    let test_run = tokio::time::timeout(test_controller.get_test_timeout(), async move {
        if mode == CheckerMode::Observer {
            run_observer_test(sdv_comms, test_controller).await
        } else if mode == CheckerMode::Reader {
            run_subscriber_test(sdv_comms, test_controller).await
        } else {
            match RobustnessChecker::builder()
                .set_comms(Arc::new(sdv_comms))
                .set_server_robustness_server(Arc::new(RpcService {
                    test_controller: test_controller.clone(),
                }))
                .build()
                .await
            {
                Ok(mut robustness_service) => {
                    run_server_test(&mut robustness_service, test_controller).await
                }
                Err(e) => {
                    error!("Robustness checker service failed to start - {e:?}");
                    false
                }
            }
        }
    })
    .await;

    match test_run {
        Ok(passed) => {
            if passed {
                info!("Robustness checker test passed");
            } else {
                info!("Robustness checker test failed");
            }
        }
        Err(e) => {
            error!("Robustness checker test timed out - {e:?}");
        }
    }
}

async fn run_observer_test(sdv_comms: SdvComms, test_controller: Arc<dyn ITestController>) -> bool {
    // We use a StreamMap to dynamically insert and remove created observers.
    // When the StreamMap is empty, the call to `next` returns None
    let mut message_stream = StreamMap::new();
    let test_controller_branch_one = test_controller.clone();
    let test_controller_branch_two = test_controller.clone();

    let registration_event_stream =
        test_controller.create_registration_event_stream(&sdv_comms).await;
    if let Err(e) = registration_event_stream {
        info!("Robustness checker couldn't create registration event stream - {e:?}");
        return test_controller.is_test_passed();
    }
    let mut registration_event_stream = registration_event_stream.unwrap();

    while !test_controller.is_test_ended() {
        // Select waits on both streams, polling both in a random order
        tokio::select! {
            // The biased keyword ensures that streams are polled in order
            biased;
            availability = registration_event_stream.next() => {
                handle_availability(availability, &mut message_stream, &sdv_comms, &test_controller_branch_one).await;
            }
            Some((_, messages)) = message_stream.next() => {
                match messages {
                    Some(received_messages) => {
                        test_controller_branch_two.on_dt_messages_received(received_messages);
                    }
                    None => {
                        info!("FooMessage observer stream ended");
                    }
                }
            }
            else => break,
        }
    }
    test_controller.is_test_passed()
}

async fn handle_availability(
    availability: Option<sdv::mw::Availability>,
    message_stream: &mut StreamMap<
        u32,
        StreamNotifyClose<
            std::pin::Pin<
                Box<
                    dyn futures::stream::Stream<Item = sdv::status::SdvResult<Vec<FooMessage>>>
                        + Send,
                >,
            >,
        >,
    >,
    sdv_comms: &SdvComms,
    test_controller: &Arc<dyn ITestController>,
) {
    match availability {
        Some(sdv::mw::Availability::Available) => {
            info!("Service is available");
            if let Ok(observer) = test_controller.create_observer(sdv_comms).await {
                message_stream.insert(1, StreamNotifyClose::new(observer));
            }
        }
        Some(sdv::mw::Availability::Unavailable) => {
            info!("Service is unavailable");
            message_stream.remove(&1);
        }
        None => {
            error!("Service registration event stream ended");
        }
    }
    test_controller.on_availability_received(availability);
}

async fn run_subscriber_test(
    sdv_comms: SdvComms,
    test_controller: Arc<dyn ITestController>,
) -> bool {
    let registration_event_stream =
        test_controller.create_registration_event_stream(&sdv_comms).await;
    if let Err(e) = registration_event_stream {
        info!("Robustness checker couldn't create registration event stream - {e:?}");
        return test_controller.is_test_passed();
    }
    let mut registration_event_stream = registration_event_stream.unwrap();

    let availability_notifier = Arc::new(Notify::new());
    let availability_notifier_clone = availability_notifier.clone();
    let service_available = Arc::new(AtomicBool::new(false));
    let service_available_clone = service_available.clone();
    let test_controller_availability = test_controller.clone();

    tokio::spawn(async move {
        while !test_controller_availability.is_test_ended() {
            let availability_event = registration_event_stream.next().await;
            test_controller_availability.on_availability_received(availability_event.clone());
            match availability_event {
                Some(sdv::mw::Availability::Available) => {
                    info!("Service is available");
                    availability_notifier_clone.notify_one();
                }
                Some(sdv::mw::Availability::Unavailable) => {
                    info!("Service is unavailable");
                    service_available_clone.store(false, Ordering::Release);
                }
                None => {
                    error!("Service registration event stream ended");
                }
            }
        }
    });

    while !test_controller.is_test_ended() {
        availability_notifier.notified().await;
        service_available.store(true, Ordering::Release);

        if let Ok(robustness_message_subscriber) =
            test_controller.create_subscriber(&sdv_comms).await
        {
            let mut interval = test_controller.get_polling_interval();
            while service_available.load(Ordering::Acquire) && !test_controller.is_test_ended() {
                test_controller
                    .on_dt_messages_received(robustness_message_subscriber.read_next_messages(10));
                interval.tick().await;
            }
        }
    }
    test_controller.is_test_passed()
}

async fn run_server_test(
    _robustness_service: &mut RobustnessChecker,
    test_controller: Arc<dyn ITestController>,
) -> bool {
    let mut interval = test_controller.get_polling_interval();

    while !test_controller.is_test_ended() {
        interval.tick().await;
    }
    test_controller.is_test_passed()
}

struct RpcService {
    test_controller: Arc<dyn ITestController>,
}

#[async_trait::async_trait]
impl RobustnessServer for RpcService {
    async fn DoubleNum(
        &self,
        _caller_id: sdv::comms::id::ServiceFqin,
        request: &RobustnessRequest,
    ) -> sdv::status::SdvResult<RobustnessResponse> {
        let val = request.request.value;
        let response = RobustnessResponse {
            response: Some(RobustnessMessage { value: val * 2, ..Default::default() }).into(),
            ..Default::default()
        };
        self.test_controller.on_rpc_request_received(request);
        Ok(response)
    }
}
