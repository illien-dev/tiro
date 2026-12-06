//! Stands in for `brotli-decompressor` (see `patches/README.md`): the part of its API the
//! `wuff` crate calls to open a WOFF2 font. No stream is read: every one fails.
#![no_std]

use core::marker::PhantomData;

pub trait SliceWrapper<T> {
    fn slice(&self) -> &[T];
}

pub trait SliceWrapperMut<T>: SliceWrapper<T> {
    fn slice_mut(&mut self) -> &mut [T];
}

pub trait Allocator<T> {
    type AllocatedMemory: SliceWrapper<T> + SliceWrapperMut<T> + Default;
    fn alloc_cell(&mut self, len: usize) -> Self::AllocatedMemory;
    fn free_cell(&mut self, data: Self::AllocatedMemory);
}

pub enum BrotliResult {
    ResultSuccess,
    NeedsMoreInput,
    NeedsMoreOutput,
    ResultFailure,
}

pub struct BrotliState<A, B, C>(PhantomData<(A, B, C)>);

impl<A, B, C> BrotliState<A, B, C> {
    pub fn new(_: A, _: B, _: C) -> Self {
        Self(PhantomData)
    }
}

#[allow(non_snake_case, clippy::too_many_arguments)]
pub fn BrotliDecompressStream<A, B, C>(
    _available_in: &mut usize,
    _input_offset: &mut usize,
    _input: &[u8],
    _available_out: &mut usize,
    _output_offset: &mut usize,
    _output: &mut [u8],
    _total_out: &mut usize,
    _state: &mut BrotliState<A, B, C>,
) -> BrotliResult {
    BrotliResult::ResultFailure
}
