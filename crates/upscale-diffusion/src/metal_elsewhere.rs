//! [`crate::metal`] off the Mac, where there is no Metal and nothing in it is ever made.

use crate::MacShaders;
use crate::config::Config;
use crate::gguf::Gguf;
use crate::klein::network::{At, Job, Shape};
use crate::weights::Weights;
use crate::{Fault, LoadError};
use candle_core::{Device, Result, Tensor};
use std::sync::Arc;

pub(crate) enum Steps {}
pub(crate) enum Units {}
pub(crate) enum Vae {}
pub(crate) enum Klein {}

pub(crate) fn load(_: &Device, _: &Config, _: MacShaders) -> (Option<Steps>, Option<Arc<Units>>) {
    (None, None)
}

impl Steps {
    pub(crate) fn modulate(&self, _: &Tensor, _: &Tensor, _: &Tensor) -> Result<Tensor> {
        match *self {}
    }
    pub(crate) fn residual(&self, _: &Tensor, _: &Tensor, _: &Tensor, _: Option<&Tensor>) -> Result<Tensor> {
        match *self {}
    }
    pub(crate) fn turn(&self, _: &Tensor, _: &Tensor, _: &Tensor, _: &Tensor) -> Result<Tensor> {
        match *self {}
    }
}

impl Units {
    pub(crate) fn product(&self, _: &Tensor, _: &Tensor, _: Option<&Tensor>, _: bool) -> Result<Tensor> {
        match *self {}
    }
    pub(crate) fn attend(&self, _: &Tensor, _: &Tensor, _: &Tensor, _: bool) -> Result<Tensor> {
        match *self {}
    }
}

impl Vae {
    pub(crate) fn load(_: &mut Weights, _: &Device, _: usize, _: usize) -> std::result::Result<Option<Vae>, LoadError> {
        Ok(None)
    }
    pub(crate) fn encode(&self, _: &[f32], _: usize, _: &dyn Fn() -> bool) -> std::result::Result<Vec<f32>, Fault> {
        match *self {}
    }
    pub(crate) fn decode(&self, _: &[f32], _: usize, _: &dyn Fn() -> bool) -> std::result::Result<Vec<f32>, Fault> {
        match *self {}
    }
}

impl Klein {
    pub(crate) fn load(_: &mut Gguf, _: &Job<'_>, _: &Device, _: MacShaders) -> std::result::Result<Option<Klein>, LoadError> {
        Ok(None)
    }
    pub(crate) fn shape(&self) -> Shape {
        match *self {}
    }
    pub(crate) fn shaders(&self) -> MacShaders {
        match *self {}
    }
    pub(crate) fn velocity(&self, _: &[f32], _: &[f32], _: At, _: &dyn Fn() -> bool, _: &dyn Fn(usize)) -> std::result::Result<Vec<f32>, Fault> {
        match *self {}
    }
}
