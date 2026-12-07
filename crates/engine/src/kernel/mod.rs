//! Architecture-specific kernels behind a runtime-selected [`Kernel`].

mod dispatch;
mod portable;

#[cfg(target_arch = "aarch64")]
mod aarch64;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm32;
#[cfg(target_arch = "x86_64")]
mod x86_64;

pub use dispatch::Kernel;
