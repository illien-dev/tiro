//! Stands in for `image-webp` (see `patches/README.md`): the part of its API the `image`
//! crate calls, and `resvg` in the tests. No WebP is read or written; opening one fails, so nothing else here runs.

use std::convert::Infallible;
use std::io::{self, BufRead, Seek, Write};
use std::marker::PhantomData;
use std::num::NonZeroU16;

/// Why a WebP was not read.
#[derive(Debug)]
pub enum DecodingError {
    IoError(io::Error),
    NoMoreFrames,
    /// This build reads no WebP.
    Unsupported,
}

impl std::fmt::Display for DecodingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this build reads no WebP")
    }
}

impl std::error::Error for DecodingError {}

/// Why a WebP was not written.
#[derive(Debug)]
pub enum EncodingError {
    IoError(io::Error),
    /// This build writes no WebP.
    Unsupported,
}

impl std::fmt::Display for EncodingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this build writes no WebP")
    }
}

impl std::error::Error for EncodingError {}

pub enum LoopCount {
    Forever,
    Times(NonZeroU16),
}

pub enum ColorType {
    L8,
    La8,
    Rgb8,
    Rgba8,
}

/// Never made: [`WebPDecoder::new`] always fails.
pub struct WebPDecoder<R>(Infallible, PhantomData<R>);

impl<R: BufRead + Seek> WebPDecoder<R> {
    pub fn new(_: R) -> Result<Self, DecodingError> {
        Err(DecodingError::Unsupported)
    }

    pub fn is_animated(&self) -> bool {
        match self.0 {}
    }

    pub fn set_background_color(&mut self, _: [u8; 4]) -> Result<(), DecodingError> {
        match self.0 {}
    }

    pub fn dimensions(&self) -> (u32, u32) {
        match self.0 {}
    }

    pub fn has_alpha(&self) -> bool {
        match self.0 {}
    }

    pub fn output_buffer_size(&self) -> Option<usize> {
        match self.0 {}
    }

    pub fn read_image(&mut self, _: &mut [u8]) -> Result<(), DecodingError> {
        match self.0 {}
    }

    pub fn icc_profile(&mut self) -> Result<Option<Vec<u8>>, DecodingError> {
        match self.0 {}
    }

    pub fn exif_metadata(&mut self) -> Result<Option<Vec<u8>>, DecodingError> {
        match self.0 {}
    }

    pub fn xmp_metadata(&mut self) -> Result<Option<Vec<u8>>, DecodingError> {
        match self.0 {}
    }

    pub fn loop_count(&self) -> LoopCount {
        match self.0 {}
    }

    pub fn num_frames(&self) -> u32 {
        match self.0 {}
    }

    pub fn read_frame(&mut self, _: &mut [u8]) -> Result<u32, DecodingError> {
        match self.0 {}
    }
}

pub struct WebPEncoder<W>(W);

impl<W: Write> WebPEncoder<W> {
    pub fn new(w: W) -> Self {
        Self(w)
    }

    pub fn set_icc_profile(&mut self, _: Vec<u8>) {}

    pub fn set_exif_metadata(&mut self, _: Vec<u8>) {}

    pub fn encode(self, _: &[u8], _: u32, _: u32, _: ColorType) -> Result<(), EncodingError> {
        Err(EncodingError::Unsupported)
    }
}
