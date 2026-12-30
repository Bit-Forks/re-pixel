//! [`crate::metal`] off the Mac, where there is no Metal and nothing in it is ever made.

use crate::MacShaders;
use crate::config::Config;
use crate::weights::Weights;
use crate::{Fault, LoadError};
use candle_core::{Device, Result, Tensor};
use std::sync::Arc;

pub(crate) enum Steps {}
pub(crate) enum Units {}
pub(crate) enum Vae {}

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
