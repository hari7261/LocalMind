#[path = "../../../../shared/intent.rs"]
mod intent;
#[cfg(any(target_os = "android", test))]
mod documents;
#[cfg(any(target_os = "android", test))]
mod prompt;
#[cfg(any(target_os = "android", test))]
mod store;

#[cfg(target_os = "android")]
mod mobile;
#[cfg(target_os = "android")]
pub use mobile::run;
