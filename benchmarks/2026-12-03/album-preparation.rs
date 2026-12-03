// Copyright 2026 - developers of the grammers project.
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts heap allocations while selecting album items for upload. Prepared
//! requests contain real generated TL types. Reinsert each selected item to
//! reuse the same fixture across passes without an upload or serialization.
//!
//! Run in PowerShell from the workspace root with matching cargo and rustc:
//!
//! ```powershell
//! $build = cargo build --locked --release -j 2 -p grammers-tl-types --lib --message-format=json
//! if ($LASTEXITCODE) { throw 'Building grammers-tl-types failed' }
//! $rlib = $build | ConvertFrom-Json | Where-Object {
//!     $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'grammers_tl_types'
//! } | ForEach-Object { $_.filenames } | Where-Object { $_ -like '*.rlib' }
//! $probe = Join-Path ([IO.Path]::GetTempPath()) 'grammers-album-preparation.exe'
//! rustc --edition=2024 -O --extern "grammers_tl_types=$rlib" benchmarks/2026-12-03/album-preparation.rs -o $probe
//! if ($LASTEXITCODE) { throw 'Building the allocation probe failed' }
//! & $probe
//! ```

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use grammers_tl_types::{enums::InputMedia, types};

const PASSES: usize = 10_000;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

struct CountingAllocator;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

// SAFETY: every operation delegates to System with the caller's original
// pointer and layout. The counters allocate no memory themselves.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn needs_upload(media: &InputMedia) -> bool {
    matches!(
        media,
        InputMedia::UploadedPhoto(_)
            | InputMedia::PhotoExternal(_)
            | InputMedia::UploadedDocument(_)
            | InputMedia::DocumentExternal(_)
    )
}

fn prepare_album(items: &mut [Option<InputMedia>], clone_inputs: bool) {
    for item in items {
        if clone_inputs {
            let raw = item.clone().expect("fixture always contains media");
            if needs_upload(&raw) {
                *item = Some(black_box(raw));
            }
        } else if let Some(raw) = item.take_if(|raw| needs_upload(raw)) {
            *item = Some(black_box(raw));
        }
    }
}

fn main() {
    let mut items: Vec<Option<InputMedia>> = (0..10)
        .map(|i| {
            let media = if i % 2 == 0 {
                types::InputMediaPhotoExternal {
                    spoiler: false,
                    url: "a".repeat(64),
                    ttl_seconds: None,
                }
                .into()
            } else {
                types::InputMediaPhoto {
                    spoiler: false,
                    live_photo: false,
                    id: types::InputPhoto {
                        id: 1,
                        access_hash: 2,
                        file_reference: vec![3; 128],
                    }
                    .into(),
                    ttl_seconds: None,
                    video: None,
                }
                .into()
            };
            Some(media)
        })
        .collect();

    for clone_inputs in [true, false, true, false] {
        let allocations_before = ALLOCATIONS.load(Relaxed);
        let bytes_before = ALLOCATED_BYTES.load(Relaxed);
        for _ in 0..PASSES {
            prepare_album(black_box(&mut items), clone_inputs);
        }
        let allocations = ALLOCATIONS.load(Relaxed) - allocations_before;
        let bytes = ALLOCATED_BYTES.load(Relaxed) - bytes_before;
        let mode = if clone_inputs { "clone" } else { "take_if" };
        println!("{mode} passes={PASSES} allocations={allocations} bytes={bytes}");
    }
}
