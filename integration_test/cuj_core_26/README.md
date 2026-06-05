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

# CUJ_CORE_26 SOME/IP sample

Sample of an SDV service that communicates with an external SOME/IP service,
using large payloads.

## Build

The sample is built and deployed as a dependency of a default SDV image. The
SOME/IP counterpart can be found under
`samples/virtual_ecu/src/samples/cuj-core-26` with instructions on how to build
and run.

### Middleware generation

See samples/vsidl/implementation_example/README.md to generate
Middleware code.

This sample depends on SOME/IP Vehicle Catalog definitions:
`ServiceBundleCuj26`, from
`some_ip/integration_test/catalog/bundles/cuj_core_26/cuj26.vsidl`

SOME/IP translation logic depends on the mapping in:

`some_ip/integration_test/catalog/mappings/external_cuj26_publisher.vsidl`
`some_ip/integration_test/catalog/mappings/cuj26_sdv_someip.vsidl`

## Usage

Sample demonstrates a SOME/IP publisher and subscriber communicating with a SDV
subscriber and publisher. It can be tested together with a sample service that
uses vSomeIp library.

### Prerequisites

See `samples/virtual_ecu/src/samples/cuj-core-26/README.md` for instructions on
how to start the SOME/IP publisher (This can be done before or after starting
the SDV service bundle).

***Note*** Make sure that network is properly configured. Following setup is
expected when running on Cuttlefish:

- In the SDV VM the `eth1` interface should have IPv4 address `192.168.98.3`
    and output of `ip route` should contain `224.0.0.0/4 dev eth1 scope link`.
- On the host the `cvd-ebr` interface should have IPv4 address `192.168.98.1`
    and output of `ip route` should contain `224.0.0.0/4 dev cvd-ebr scope
    link`.

### Start sample

- SDV image should be deployed with SOME/IP agents enabled. To start such
    image locally:

```bash
cvd create --extra_kernel_cmdline="androidboot.sdv.someip.enable=true"
```

- Restart `adb` with root permissions, if you haven't already: `adb root`

- Set the appropriate orchestrator config for the sample and restart the VM:
    `adb shell setprop persist.sdv.orchestrator_config_path
    "etc/orch/cuj26_vm_orch.config" adb reboot`

- `ServiceBundleCuj26` should now be started. You can verify this by checking
    the logs via `logcat | grep sample_cuj_26`. The output should resemble the
    following:

    ```bash
    12-12 16:20:03.083   586   586 D com_android_sdv_sample_someip_ServiceBundleCuj26_instance: cuj26_someip_sample: Creating instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
    12-12 16:20:03.083   586   586 D com_android_sdv_sample_someip_ServiceBundleCuj26_instance: cuj26_someip_sample: Starting instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
    12-12 16:20:03.122   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj26_instance: cuj26_someip_sample: Waiting for CUJ26 SOME/IP publisher
    12-12 16:20:03.388   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj26_instance: cuj26_someip_sample: Published payload susccessfully
    12-12 16:20:03.641   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj26_instance: cuj26_someip_sample: Published payload susccessfully
    ...
    ```

- After starting the external counterpart (`samples/virtual_ecu/src/samples/cuj-core-26/README.md`), the following logs should start to appear:

    ```bash
    12-12 16:20:07.554 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: CUJ26 SOME/IP payload publisher is registered! 12-12
    16:20:07.811 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: So far received 1 messages successfully! 12-12
    16:20:07.811 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: Message has value 42 and payload length 300000 12-12
    16:20:08.058 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: So far received 2 messages successfully! 12-12
    16:20:08.058 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: Message has value 42 and payload length 300000 12-12
    16:20:08.306 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: So far received 3 messages successfully! 12-12
    16:20:08.306 586 592 D
    com_android_sdv_sample_someip_ServiceBundleCuj26_instance:
    cuj26_someip_sample: Message has value 42 and payload length 300000
    ```
