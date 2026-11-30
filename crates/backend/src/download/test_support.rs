//! The fake transport the download tests run against.
//!
//! `transfer` takes a `&ureq::Agent`, and ureq lets an agent be built over a
//! chosen transport. `Fixture` replays bytes its caller hands it, so a test can
//! say exactly what the provider sent - a whole zip, a truncated body, an HTML
//! page - without a network. Real requests are out of scope here.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
};

pub(crate) fn never() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[derive(Debug)]
pub(crate) struct Fixture(pub(crate) &'static [u8]);

impl Connector for Fixture {
    type Out = FixtureTransport;

    fn connect(
        &self,
        _: &ConnectionDetails,
        _: Option<()>,
    ) -> std::result::Result<Option<Self::Out>, ureq::Error> {
        Ok(Some(FixtureTransport {
            body: self.0,
            buffers: LazyBuffers::new(1024, 1024),
        }))
    }
}

#[derive(Debug)]
pub(crate) struct FixtureTransport {
    body: &'static [u8],
    buffers: LazyBuffers,
}

impl Transport for FixtureTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(
        &mut self,
        _: usize,
        _: NextTimeout,
    ) -> std::result::Result<(), ureq::Error> {
        Ok(())
    }

    fn await_input(&mut self, _: NextTimeout) -> std::result::Result<bool, ureq::Error> {
        let receive = self.buffers.input_append_buf();
        let size = receive.len().min(self.body.len());
        receive[..size].copy_from_slice(&self.body[..size]);
        self.body = &self.body[size..];
        self.buffers.input_appended(size);
        Ok(size != 0)
    }

    fn is_open(&mut self) -> bool {
        !self.body.is_empty()
    }
}
