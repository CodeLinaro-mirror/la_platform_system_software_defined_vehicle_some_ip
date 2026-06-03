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

use protobuf::Message;

use sdv::mw::SdvComms;
use sdv::mw::SubscribeOptions;
use sdv::mw::clientlib;
use tracing::info_span;

use com_android_sdv_someip_benchmark_interface_rpc::Client;
use sdv_mw_rs_com_android_sdv_sample_someip_some_ip_benchmark::{
    ClientDescriptors, SubscriberDescriptors,
};
use someip_messages_catalog::complex_message::*;

/// Main entry point for complex benchmark
pub(crate) async fn benchmark_main(
    sdv_comms: SdvComms,
    interval_ms: u32,
    msg_per_burst: u32,
    num_bursts: u32,
) {
    let subscription_descriptor = SubscriberDescriptors::<DeepNestedStruct>::DEEP_NESTED_STRUCT;

    crate::wait_for_benchmark_publisher(&sdv_comms, subscription_descriptor).await;
    log::debug!("SOME/IP complex benchmark publisher is registered!");

    let client_descriptor = ClientDescriptors::<Client>::BENCHMARK_INTERFACE;
    let client = crate::create_benchmark_client(&sdv_comms, client_descriptor).await;
    let mut payload_observer = clientlib::create_observer(
        &sdv_comms,
        subscription_descriptor,
        &SubscribeOptions::default(),
    )
    .await
    .expect("Unable to create observer");

    let mut durations = Vec::new();
    let test_payload = create_message();

    let test_params = StartComplexOutflowTestRequest {
        interval_ms,
        num_bursts,
        msg_per_burst,
        benchmark_payload: Some(test_payload).into(),
        ..Default::default()
    };

    let num_messages = num_bursts * msg_per_burst;

    if let Err(e) = client.StartComplexOutflowTest(&test_params).await {
        log::error!("Error starting SOME/IP benchmark service, RPC returned {e:?}");
        return;
    } else {
        let reference_message = create_message();
        let test_result =
            crate::monitor_publication(&mut payload_observer, num_messages, reference_message)
                .await;
        durations.push(test_result);
    }

    // benchmark serialization without reflection
    for _ in 0..num_bursts {
        let test_payload = create_message();
        let serialization_span = info_span!("serialize_complex_message_proto").entered();
        if let Err(e) = test_payload.write_length_delimited_to_bytes() {
            log::error!("Error while serializing payload - {e:?}");
        }
        serialization_span.exit();
    }
}

fn create_message() -> DeepNestedStruct {
    let ac = AC {
        ac_f1: Some(ACA {
            aca_f1: vec![213.0f32; 3],
            aca_f2: 2.4f32,
            aca_f3: vec![123.0f32; 6],
            aca_f4: CommonEnum::V3.into(),
            aca_f5: -28.6f32,
            ..Default::default()
        })
        .into(),
        ac_f2: Some(ACB {
            acb_f1: 347862351, // can be 2^32
            acb_f2: 172434533, // can be 2^32
            acb_f3: 26,        // u8
            acb_f4: 526353,    // enum, translated to u8
            acb_f5: 26,        // u8
            acb_f6: CommonEnum::V4.into(),
            acb_f7: vec![ACBA { acba_f1: 253645, acba_f2: 9235, ..Default::default() }; 12],
            ..Default::default()
        })
        .into(),
        ac_f3: Some(ACC {
            acc_f1: vec![5.4f32; 2],
            acc_f2: vec![3.2f32; 3],
            acc_f3: 3.4f32,
            acc_f4: vec![5.4f32; 2],
            acc_f5: vec![3.2f32; 3],
            acc_f6: -3.4f32,
            acc_f7: CommonEnum::V7.into(),
            ..Default::default()
        })
        .into(),
        ac_f4: Some(ACD {
            acd_f1: 93, // u8
            acd_f2: CommonEnum::V5.into(),
            acd_f3: vec![
                ACDA {
                    acda_f1: CommonEnum::V3.into(),
                    acda_f2: 39, /* u8 */
                    ..Default::default()
                };
                10
            ],
            ..Default::default()
        })
        .into(),
        ac_f5: Some(ACE { ace_f1: vec![2.0f32; 3], ace_f2: vec![5.5f32; 3], ..Default::default() })
            .into(),
        ac_f6: Some(ACF { acf_f1: 234.0f32, ..Default::default() }).into(),
        ac_f7: Some(ACG {
            acg_f1: 252, // u8
            acg_f2: vec![
                ACGA {
                    acga_f1: CommonEnum::V5.into(),
                    acga_f2: CommonEnum::V6.into(),
                    ..Default::default()
                };
                4
            ],
            ..Default::default()
        })
        .into(),
        ac_f8: Some(ACH {
            ach_f1: CommonEnum::V5.into(),
            ach_f2: vec![4.5f32; 2],
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };

    let data = A {
        a_f1: Some(AA { aa_f1: 232, aa_f2: vec![CommonEnum::V1.into(); 31], ..Default::default() })
            .into(),
        a_f2: Some(AB { ab_f1: 41, ab_f2: 59, ab_f3: 189, ..Default::default() }).into(),
        a_f3: CommonEnum::V2.into(),
        a_f4: CommonEnum::V3.into(),
        a_f5: 6719804,
        a_f6: 126, // u8
        a_f7: CommonEnum::V4.into(),
        a_f8: vec![ac; 64],
        ..Default::default()
    };

    DeepNestedStruct { data: Some(data).into(), ..Default::default() }
}
