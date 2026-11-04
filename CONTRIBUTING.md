# Contributing

Follow [AGENTS.md](AGENTS.md) for task tracking, reference evidence, verification, and source ownership.
Use `python3 scripts/cargo.py` for local Cargo commands.

## Local testing without a hardware gamepad

Set `KULUU_DISABLE_GAMEPAD` to omit hardware controller discovery and polling:

```sh
KULUU_DISABLE_GAMEPAD=1 python3 scripts/run-client.py
```

Keyboard, mouse, and test-only virtual input remain available.
Use this workaround when USB Switch Pro phantom input interrupts local testing.
Remove the variable when testing a corrected upstream backend.
The default launch continues to use Bevy's standard Gilrs backend.

## Optional DLSS and neural uplift builds

Default builds omit DLSS and neural uplift.
SDK-free native builds use:

```sh
python3 scripts/cargo.py build --locked -p kuluu --no-default-features --features native-window
```

The `dlss` feature enables Super Resolution through Bevy and `dlss_wgpu`.
The `enhanced-neural-uplift` feature also enables the Windows-only neural-rendering integration in `kuluu-dlss-nr`.
Neither feature establishes reference-client fidelity.

The locked `dlss_wgpu 6.0.0` uses the DLSS SDK v310.9.1 and wgpu 30.
Its [upstream setup guide](https://github.com/bevyengine/dlss_wgpu/tree/abcb93452dc548a6f0061e106d1f058511bb02b6) specifies the SDK and toolchain requirements.

1. Obtain the [DLSS SDK v310.9.1](https://github.com/NVIDIA/DLSS/tree/v310.9.1) under its license.
2. Set `DLSS_SDK` to its absolute directory, containing `include` and `lib`.
3. Install the Vulkan SDK and set `VULKAN_SDK` to its absolute directory.
4. Install Clang and libclang for bindgen.
5. Run the selected feature check and build:

```sh
python3 scripts/cargo.py check --locked -p kuluu --features native-window,dlss
python3 scripts/cargo.py build --locked -p kuluu --features native-window,dlss

# Windows neural-uplift integration:
python3 scripts/cargo.py check --locked -p kuluu --features native-window,enhanced-neural-uplift
python3 scripts/cargo.py build --locked -p kuluu --features native-window,enhanced-neural-uplift
```

The DLSS renderer requires Vulkan.
The upstream SDK provides Windows and Linux libraries; this configuration is unsupported on macOS.
On the macOS development host, the feature check fails without `DLSS_SDK` and reports missing wgpu Vulkan types.
Installing headers alone does not establish macOS support.
Windows and Linux SDK builds require verification on their respective hosts.
Neural uplift is compiled only on Windows; Linux DLSS support does not enable that integration.

For deployment, follow the upstream runtime-library and license instructions.
The neural-uplift integration separately loads `nvngx_dlssnr.dll` beside the executable.
An absent neural runtime leaves that integration unavailable.
SDK headers and successful compilation do not establish runtime availability or rendering correctness.

### Bindgen dependency compatibility

Bindgen 0.73.2 allows syn 2 or 3, but prettyplease 0.2.37 consumes syn 2 syntax trees.
The lockfile therefore resolves bindgen to the existing syn 2.0.117 package.
Other dependencies retain syn 3 where already selected.
Keep `--locked` when verifying these features.
After dependency updates, inspect both edges:

```sh
python3 scripts/cargo.py tree --locked -p kuluu --features native-window,enhanced-neural-uplift -p bindgen
python3 scripts/cargo.py check --locked -p kuluu --features native-window,enhanced-neural-uplift
```

A `syn::file::File: syn::parse_quote::ParseQuote` error in bindgen's prettyplease call indicates incompatible syn types.
Adding syn features does not resolve a mismatch between major versions.
