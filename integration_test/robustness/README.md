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

# Robustness checker

An SDV service that executes robustness CUJs. The robustness test can:

- Create a subscriber: The subscriber's behavior is tailored to expect multiple restarts of the publishing service.
The subscriber's behavior can be controlled by 2 test properties (see below) and an implementation of an `ITestController` interface.

- Create a RPC server: The RPC server will expect at least 1 call. Upon completing the request, the service bundle will stop execution. It is expected that a test executor will restart the service bundle to complete the robustness test - the corresponding client is expected to handle these restarts gracefully

## Build

The sample is built and deployed as a dependency of a default SDV image.

### Middleware generation

This subscriber depends on Vehicle Catalog definitions: `RobustnessSubscriberChecker`
from `some_ip/integration_test/catalog/bundles/robustness/robustness.vsidl`

## Usage

The sample demonstrates a subscriber to the `FooMessage` topic. It can be tested together with a service
that publishes the `com.android.sdv.sample.foo.FooMessage` topic.

The sample also demonstrates a server of the `RobustnessServer` RPC interface. It can be tested together with a service that requests the `com.android.sdv.someip.RobustnessServer` interface.

The sample's behavior is controlled via 2 properties:

- `persist.com.sdv.google.sample.checker_mode` instructs the test how to what mode to run in - subscribe to published data (either via an observer or a subscriber that polls) or serve an RPC interface

- `persist.com.sdv.google.sample.checker_cuj` instructs the test what assertions to perform on the incoming data and how to parameterize certain test aspects

### ITestController

This interface can be used to customize the test behavior for different CUJs.

- `get_test_timeout` -> deterimines the test timeout

- `is_test_ended` -> determines if the test should terminate execution

- `is_test_passed` -> determines if the test has passed

- `on_availability_received` -> notifies the test controller about a status change in the publisher's availability

- `create_registration_event_stream` -> creates a subscriber to changes in the publisher's availability status. It is the responsibility of each test controller to specify which variant of the publication they are subscribing to. Specific CUJs may want to specify different behavior when creating this subscriber (for example, tolerate failure, number of acceptable retries etc.)

- `create_observer` -> creates a DT observer of the publisher's messages. It is the responsibility of each test controller to specify which variant of the publication they are subscribing to. Specific CUJs may want to specify different behavior when creating this subscriber (for example, tolerate failure, number of acceptable retries etc.)

- `on_dt_messages_received` -> notifies the test controller about new messages received from the publisher

### Start sample

The sample is included as part of a sample APEX. To start running instances of
this bundle, launch an SDV image with SOME/IP broker and stack agents enabled.
To do this locally, if you haven't already:

```bash
cvd create --extra_kernel_cmdline="androidboot.sdv.someip.enable=true"
```

Ensure you have root access:

```
adb root
```

The bundle can be started in the following manner:

```
adb shell sdv_service_bundle start local-vm:com.android.sdv.sample.someip.RobustnessChecker/instance1
```
