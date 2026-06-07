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

# SOME/IP multipub sample and tester

Sample of an SDV service that publishes to a multipub topic with the SOME/IP
counterpart service defined in
`virtual_ecu/src/integration_test/temperature-tester`.

## Build

The sample is built and deployed as a dependency of a default SDV image,
included as part of the SOME/IP samples apex.

### Middleware generation

This sample depends on VSIDL definitions: `TemperatureSensor` from
`some_ip/integration_test/catalog/bundles/multipub/temperature_system.vsidl`

The payload message is defined in
`some_ip/integration_test/catalog/protos/temperature.proto`.

The SOME/IP translation logic depends on the mapping in
`some_ip/integration_test/catalog/mappings/temperature_sdv_someip.vsidl`.
The mapping includes translation logic for the payload itself and the service,
method and event IDs to be used when communicating over SOME/IP.

## Usage

This sample demonstrates how SOME/IP broker can translate multipub topics to a
SOME/IP event. The sample service bundle is meant to be started multiple times
with different instance names. Currently, the expected instance names of this
sample follow this pattern: "instance_{NUM}" where `NUM` is a single digit
number (0-9).

The payload message contains a `publisher_id` field, which matches the value of
`NUM`.

Sample should be run on a SDV instance, with SOME/IP stack and broker enabled:

```bash
cvd create --extra_kernel_cmdline="androidboot.sdv.someip.enable=true"
```

The sample is included as part of the SOME/IP sample APEX. To start running
instances of this bundle, ensure you have root access:

```
adb root
```

The bundle with `publisher_id=1` can be started in the following manner:

```
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.someip.TemperatureSensor/instance1
```

For `publisher_id=2`: `adb shell sdv_service_bundle start
local-vm:com.android.sdv.sample.someip.TemperatureSensor/instance2`

The SOME/IP counterpart defined in
`virtual_ecu/src/integration_test/temperature-tester` expects two publishers
with IDs 1 and 2 to be running to be able to complete successfully.
