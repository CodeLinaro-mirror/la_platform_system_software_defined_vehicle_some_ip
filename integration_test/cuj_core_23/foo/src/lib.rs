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
//! SOME/IP sample publisher and server for CUJ_CORE-23.

use com_android_sdv_sample_someip_cuj23_sdv_interface_rpc::Interface as Cuj23SdvInterface;
use std::sync::Arc;

use sdv::comms::id::ServiceFqin;
use sdv::mw::SdvComms;
use sdv::mw::clientlib;
use sdv_mw_rs_com_android_sdv_sample_someip_service_bundle_cuj23_foo::{
    PublisherDescriptors, ServiceBundleCuj23Foo,
};

use someip_messages_catalog::cuj23_sdv_message::{AddTenRequest, AddTenResponse, Cuj23SdvPayload};
use tokio::time::Duration;

const PUBLISH_INTERVAL_MILLIS: u64 = 1000;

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

/// Main entry point for service bundle
async fn bundle_main(sdv_comms: SdvComms) {
    let payload_publisher = clientlib::create_publisher(
        &sdv_comms,
        PublisherDescriptors::<Cuj23SdvPayload>::CUJ23_SDV_PAYLOAD,
    )
    .await
    .expect("CUJ23 Foo publisher must be created");

    let _service = ServiceBundleCuj23Foo::builder()
        .set_comms(Arc::new(sdv_comms))
        .set_server_cuj23_sdv_interface(Arc::new(Cuj23SdvInterfaceImpl::new()))
        .build()
        .await
        .expect("Unable to create Cuj23SdvInterface server");

    tokio::spawn(async move { publish(payload_publisher).await });

    std::future::pending::<()>().await;
}

async fn publish(payload_publisher: sdv::mw::Publisher<Cuj23SdvPayload>) {
    let mut value = 0;
    loop {
        let publish_payload = Cuj23SdvPayload { value, ..Default::default() };
        value += 1;
        tokio::time::sleep(Duration::from_millis(PUBLISH_INTERVAL_MILLIS)).await;
        if let Err(err) = payload_publisher.publish(&publish_payload) {
            log::error!("Error publishing {err:?}");
        } else {
            log::debug!("Published payload successfully");
        }
    }
}

struct Cuj23SdvInterfaceImpl {}

impl Cuj23SdvInterfaceImpl {
    fn new() -> Self {
        Cuj23SdvInterfaceImpl {}
    }
}

#[async_trait::async_trait]
impl Cuj23SdvInterface for Cuj23SdvInterfaceImpl {
    async fn AddTen(
        &self,
        fqin: ServiceFqin,
        request: &AddTenRequest,
    ) -> sdv::status::SdvResult<AddTenResponse> {
        log::info!(
            "Received request for AddTen method from Bundle {}. Request: {}",
            fqin.get_service_bundle_name(),
            request.request
        );
        let response = request.request + 10;
        Ok(AddTenResponse { response, ..Default::default() })
    }
}
