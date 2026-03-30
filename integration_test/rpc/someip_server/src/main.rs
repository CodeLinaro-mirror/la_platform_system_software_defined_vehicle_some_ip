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
//!  SOME/IP integration test.

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::StreamExt;
    use log::info;

    use sdv::comms::id::ServiceFqin;
    use sdv::comms::ContextRef;
    use sdv::mw::clientlib;
    use sdv::mw::Availability;
    use sdv::mw::ClientOptions;
    use sdv::mw::SdvComms;

    use com_android_sdv_someip_hey_interface_rpc::Client;
    use sdv_mw_rs_com_android_sdv_sample_someip_hey_service_client::ClientDescriptors;
    use sdv_someip_integration_test::run_vsomeip_server;
    use someip_messages_catalog::hey_rpc::HeyMessageRequest;

    const VSOMEIP_SERVER_BINARY: &str = "/vendor/bin/sdv_vsomeip_hey_tester";
    const VSOMEIP_CONFIG_FILE: &str = "/vendor/etc/vsomeip/hey_tester.json";

    #[tokio::test]
    async fn test_someip_broker_rpc() {
        // We need to init Binder for the event registration stream
        // as Binder is used internally by SDV Service Discovery.
        // Events are not emitted unless `binder::ProcessState::start_thread_pool()`
        // is called beforehand.
        binder::ProcessState::start_thread_pool();

        sdv_log::init_logger("test_someip_broker_rpc").unwrap();
        let mut server = run_vsomeip_server(VSOMEIP_SERVER_BINARY, VSOMEIP_CONFIG_FILE);
        run_sdv_rpc_client().await;
        let _ = server.kill();
        let _ = server.wait();
    }

    async fn run_sdv_rpc_client() {
        let sdv_comms = Arc::new(SdvComms { context: create_context() });
        let descriptor = ClientDescriptors::<Client>::HEY_INTERFACE;

        info!("Waiting for hey-interface to be available...");
        let Ok(mut event_stream) =
            clientlib::create_server_registration_event_stream(sdv_comms.as_ref(), descriptor)
                .await
        else {
            panic!("Failed to create registration event stream for hey-interface");
        };

        while let Some(event) = event_stream.next().await {
            if event == Availability::Available {
                info!("hey-interface is available.");
                break;
            }
        }

        info!("Creating client for hey-interface");
        let client = clientlib::create_rpc_client(
            sdv_comms.as_ref(),
            descriptor,
            ClientOptions::builder().timeout_in_sec(3).build().expect("invalid ClientOptions"),
        )
        .await
        .expect("Hey Service Client should be created");

        let request1 =
            HeyMessageRequest { request: "SDV Application".to_string(), ..Default::default() };
        let request2 = HeyMessageRequest {
            request: "another SDV application".to_string(),
            ..Default::default()
        };

        let response1 = client.SayHello(&request1).await;
        let response2 = client.SayHello(&request2).await;

        assert_eq!(response1.unwrap().response, "Hey SDV Application");
        assert_eq!(response2.unwrap().response, "Hey another SDV application");
    }

    fn create_context() -> ContextRef {
        let fqin = ServiceFqin::builder()
            .sdv_vm_name("vm")
            .sdv_package_name("com.android.sdv.sample.someip")
            .service_bundle_name("HeyServiceClient")
            .service_instance_name("instance1")
            .build()
            .unwrap();

        ContextRef::create(fqin)
    }
}
