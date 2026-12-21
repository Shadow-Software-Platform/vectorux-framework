# VectorUX Firecracker microVM Export Runner (`VUX-SPEC-12` Phase `P6.1`, `R-07`)

Immutable zero-egress Firecracker microVM specification for heavy multi-tenant SaaS export workloads (`thumbv6m-none-eabi` bare-metal ELF audits and Lavapipe/SwiftShader headless snapshots):

- **Immutable RootFS (`~1.2 GiB` SquashFS)**: `rootfs_read_only: true` preloaded with `rustc-1.89.0`, `target-thumbv6m-none-eabi`, `rust-lld`, `mesa-lavapipe`, and `swiftshader-vk`.
- **Zero Network Egress (`network_interfaces: 0`)**: Hard-validated by `vux_platform::microvm_runner::MicroVmConfig::validate()`; inputs/outputs pass exclusively through bounded virtio-vsock envelopes.
- **Warm Snapshot-Restore SLA**: `<= 125 ms` snapshot restore time with automatic slot teardown and worker-pool lease reaping (`0` orphaned sandboxes).
