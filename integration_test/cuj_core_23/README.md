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

# CUJ_CORE_23 SOME/IP sample

Sample of 2 SDV services that communicate with an external SOME/IP service, with
proper authorization policies.

## Build

The sample is built and deployed as a dependency of a default SDV image. The
SOME/IP counterpart can be found under
`samples/virtual_ecu/src/samples/cuj-core-23` with instructions on how to build
and run.

### Middleware generation

See `samples/vsidl/implementation_example/README.md` to generate
Middleware code.

This sample depends on SOME/IP Vehicle Catalog definitions:
`ServiceBundleCuj23Foo` and `ServiceBundleCuj23Bar`, from
`some_ip/integration_test/catalog/bundles/cuj_core_23/cuj23.vsidl`

SOME/IP translation logic depends on the mapping in:

`some_ip/integration_test/catalog/mappings/external_cuj23_publisher_someip.vsidl`
`some_ip/integration_test/catalog/mappings/cuj23_interface_sdv_someip.vsidl`
`some_ip/integration_test/catalog/mappings/cuj23_publication_sdv_someip.vsidl`

## Usage

Sample demonstrates a SOME/IP publisher/subscriber and RPC server/client
communicating with a SDV subscriber/client and another SDV publisher/server. It
can be tested together with a sample service that uses vSomeIp library.

### Prerequisites

See `samples/virtual_ecu/src/samples/cuj-core-023/README.md` for instructions on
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

- Start 2 VMs. Make sure that one of the VMs is running SOME/IP stack and
    broker agents. This can be achieved with the system property setting
    `androidboot.sdv.someip.enable=true` when launching the VM. To start SOME/IP
    enabled VM locally:

    ```bash
    cvd create --extra_kernel_cmdline="androidboot.sdv.someip.enable=true"
    ```

  - The VM with `androidboot.sdv.someip.enable=true` is the one running the
        SOME/IP broker. For the purpose of this README, this will be referred to
        as the "broker VM".
  - The second VM will run the 2 SDV sample services. For the purpose of
        this README, this will be referred to as the "samples VM".

- Restart `adb` on the samples VM with root permissions on , if you haven't
    already: `adb -s 0.0.0.0:6521 root`

- Set the appropriate orchestrator config for the sample and restart the VM:
    `adb -s 0.0.0.0:6521 shell setprop persist.sdv.orchestrator_config_path
    "etc/orch/cuj23_vm_orch.config" adb reboot`

- `ServiceBundleCuj23Foo` and `ServiceBundleCuj23Bar` should now both be
    started on the samples VM.

- For `ServiceBundleCuj23Foo`, you can verify this by checking the logs via
    `logcat | grep sample_foo_cuj_23`. The output should resemble the following:

```
12-12 16:20:03.083   586   586 D sample_foo_cuj_23: cuj26_someip_sample: Creating instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
12-12 16:20:03.083   586   586 D sample_foo_cuj_23: cuj26_someip_sample: Starting instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
12-12 16:20:03.122   586   592 D sample_foo_cuj_23: cuj26_someip_sample: Waiting for CUJ26 SOME/IP publisher
12-12 16:20:03.388   586   592 D sample_foo_cuj_23: cuj26_someip_sample: Published payload susccessfully
12-12 16:20:03.641   586   592 D sample_foo_cuj_23: cuj26_someip_sample: Published payload susccessfully
...
```

- For `ServiceBundleCuj23Bar`, you can verify this by checking the logs via
    `logcat | grep sample_bar_cuj_23`. The output should resemble the following:

```
12-12 16:20:03.083   586   586 D com_android_sdv_sample_someip_ServiceBundleCuj23Foo_instance: cuj26_someip_sample: Creating instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
12-12 16:20:03.083   586   586 D com_android_sdv_sample_someip_ServiceBundleCuj23Foo_instance: cuj26_someip_sample: Starting instance1:com.android.sdv.sample.someip.ServiceBundleCuj26/instance.
12-12 16:20:03.122   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj23Foo_instance: cuj26_someip_sample: Waiting for CUJ26 SOME/IP publisher
12-12 16:20:03.388   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj23Foo_instance: cuj26_someip_sample: Published payload susccessfully
12-12 16:20:03.641   586   592 D com_android_sdv_sample_someip_ServiceBundleCuj23Foo_instance: cuj26_someip_sample: Published payload susccessfully
...
```

### Expected Logs

- After starting the external counterpart
    (`samples/virtual_ecu/src/samples/cuj-core-023/README.md`), the expected
    logs can be verified on each VM.

#### VM1

```
adb -s 0.0.0.0:6520 shell
logcat | grep .*authz_service.*com-android-sdv-someip-sample-cuj23-sdv.*
```

The following logs should appear:

```
D SdvServiceManagerServer: sdv_authz::authz_service: instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Foo/instance#com-android-sdv-someip-sample-cuj23-sdv-payload-unique allows access to instance1:com.android.sdv.someip.SomeIpBroker/default, audit message: Authorization is permitted by ACL AclName("SomeIpBrokerInstance1") include statement AclStatementStr("instance1:com.android.sdv.someip.SomeIpBroker")
D SdvServiceManagerServer: sdv_authz::authz_service: instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Foo/instance#com-android-sdv-someip-sample-cuj23-sdv-interface allows access to instance1:com.android.sdv.someip.SomeIpBroker/default, audit message: Authorization is permitted by ACL AclName("SomeIpBrokerInstance1") include statement AclStatementStr("instance1:com.android.sdv.someip.SomeIpBroker")
```

#### VM2

```
adb -s 0.0.0.0:6521 shell
logcat | grep .*authz_service.*com-android-sdv-someip-cuj23-some-ip.*
```

The following logs should appear:

```
D SdvServiceManagerServer: sdv_authz::authz_service: instance1:com.android.sdv.someip.SomeIpBroker/default#com-android-sdv-someip-cuj23-some-ip-payload-unique allows access to instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Bar/instance, audit message: Authorization is permitted by ACL AclName("Cuj23BarInstance2") include statement AclStatementStr("instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Bar")
D SdvServiceManagerServer: sdv_authz::authz_service: instance1:com.android.sdv.someip.SomeIpBroker/default#com-android-sdv-someip-cuj23-some-ip-interface allows access to instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Bar/instance, audit message: Authorization is permitted by ACL AclName("Cuj23BarInstance2") include statement AclStatementStr("instance2:com.android.sdv.sample.someip.ServiceBundleCuj23Bar")
```
