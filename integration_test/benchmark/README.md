<!-- Copyright (C) 2026 The Android Open Source Project

 Licensed under the Apache License, Version 2.0 (the "License");
 you may not use this file except in compliance with the License.
 You may obtain a copy of the License at

      http://www.apache.org/licenses/LICENSE-2.0

 Unless required by applicable law or agreed to in writing, software
 distributed under the License is distributed on an "AS IS" BASIS,
 WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 See the License for the specific language governing permissions and
 limitations under the License. -->

# SOME/IP benchmark tester

Sample of an SDV service that communicates with the SOME/IP benchmark service
defined in `virtual_ecu/src/samples/pubsub-benchmark`.

This sample demonstrates how to call the SOME/IP benchmark service from within
SDV. The sample runs the "outflow" test several times with different arguments.
The sample is included as part of the SOME/IP sample APEX.

## Build

The sample is built and deployed as a dependency of a default SDV image,
included as part of the SOME/IP samples apex.

### Middleware generation

This sample depends on VSIDL definitions: `SomeIpBenchmark` from
`samples/some_ip/catalog/pubsub_benchmark/someip_benchmark.vsidl`

The benchmark can be configured to start in one of several modes: simple, complex, simulated distribution, or group message.

The payload message for the simple mode is defined in
`samples/some_ip/catalog/pubsub_benchmark/simple_benchmark/simple_message.proto`.
For the purposes of this test, this is currently a simple byte array.

The payload message for the complex mode is defined in
`samples/some_ip/catalog/pubsub_benchmark/complex_benchmark/complex_message.proto`.

The simulated distribution mode uses a variety of predefined message types (e.g., `SinglePrimitiveField`, `MixedFieldsLarge`, etc.)
as defined in `someip_messages_catalog::simulated_distribution` and is orchestrated by the
`simulated_distribution_benchmark.rs` logic. This mode is triggered via the `StartSimulatedDistributionOutflowTest` RPC.

The group message benchmark mode, orchestrated by `group_message_benchmark.rs`, is triggered via the `StartGroupMessageBenchmark` RPC.
It can operate in two sub-modes:

1. **Split Messages**: It utilizes `WheelDirectionTimestamped`, `WheelSpeedTimestamped`, and `WheelTopTimestamped` messages. The benchmark subscribes to 12 different event groups.
2. **Combined Message**: It utilizes the `CombinedWheelMessage`, which aggregates all the information from the split messages into a single message.

In both sub-modes, it measures and logs the time to the first message and the total time to receive all messages.

The SOME/IP translation logic depends on the mapping in
`samples/some_ip/catalog/pubsub_benchmark/someip_counterpart/benchmark_someip.vsidl`,
event IDs `0x8610` and `0x8611`. The mapping includes translation logic for the
payload itself and the service, method and event IDs to be used when
communicating over SOME/IP.

## Running the benchmark

Make sure the SDV instance runs the SOME/IP stack and broker. To run such
instance locally:

```bash
cvd create --extra_kernel_cmdline="androidboot.sdv.someip.enable=true"
```

Make sure to run commands in root:

```bash
adb root
adb shell
```

Ensure that the virtual SOME/IP benchmark service is started. You can find more
details in `samples/some_ip/virtual_ecu/src/samples/pubsub-benchmark/README.md`.
To start the SOME/IP service, you can run the following command:

```bash
VSOMEIP_CONFIGURATION=/vendor/etc/vsomeip/pubsub_benchmark.json VSOMEIP_BASE_PATH=/data/vendor/vsomeip/ /vendor/bin/sdv_vsomeip_pubsub_benchmark
```

To run the benchmark tester service:

```bash
sdv_service_bundle start local-vm:com.android.sdv.sample.someip.SomeIpBenchmark/instance
```

## Configuring the sample

The below properties can be used to configure the behavior of the sample.

### Mode Configuration

The default mode of this benchmark sample is the simple mode. The
`persist.com.android.sdv.sample.someip.benchmark_mode` property can be used to
set the desired mode for the benchmark. This property can be set as follows:

```bash
setprop persist.com.android.sdv.sample.someip.benchmark_mode X
```

where `X` can be 0 (simple mode), 1 (complex mode), 2 (simulated distribution mode) or 3 (group message mode).

### Interval configuration

The default interval at which the benchmark counterpart is expected to send
messages is 0 ms. This can be configured with the property
`persist.com.android.sdv.sample.someip.benchmark_interval` as follows:

```bash
setprop persist.com.android.sdv.sample.someip.benchmark_interval X
```

where `X` is the desired interval in ms between messages.
**Note:** This property is ignored in `GroupMessage` mode.

### Message size configuration

The default (and maximum) message size is 1000 bytes. This can be configured with the property
`persist.com.android.sdv.sample.someip.message_sizes`. The property can be set as
follows:

```bash
setprop persist.com.android.sdv.sample.someip.message_sizes X

```

where `X` is a comma separated list of message sizes in bytes, e.g.
`100,500,1000`.
**Note:** This property is ignored in `GroupMessage` mode.

### Message burst configuration

The benchmark is setup to send a burst of messages periodically at a specific
interval (see previous section). The message burst configuration has 2 parts:
the number of message bursts and the number of messages per burst (total number
of messages = message bursts * messages per burst). The default number of
message bursts is 500, while the default number of messages per burst is 1.

The number of message bursts can be configured with the property
`persist.com.android.sdv.sample.someip.benchmark_num_burst` while the number of
messages per burst is configured with
`persist.com.android.sdv.sample.someip.benchmark_msg_per_burst`

```bash
setprop persist.com.android.sdv.sample.someip.benchmark_num_burst X
setprop persist.com.android.sdv.sample.someip.benchmark_msg_per_burst Y
```

where `X` is the desired number of message bursts and `Y` is the desired number
of messages per burst.
**Note:** In `GroupMessage` mode, only `benchmark_msg_per_burst` is used. `benchmark_num_burst` is ignored.

### Group Message Mode

When using the `GroupMessage` mode, you can specify whether to use event groups on the SOME/IP side. This is controlled by the `persist.com.android.sdv.sample.someip.use_group_message` property to alow us compare the performance with and without grouping.

```bash
setprop persist.com.android.sdv.sample.someip.use_group_message B
```

where `B` is a boolean value (`true` or `1` to enable, `false` or `0` to disable). By default, this is `true`.
