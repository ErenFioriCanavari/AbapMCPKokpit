//! ADT'si olmayan SAP sistemlerini (ör. NetWeaver 7.00) SOAP-RFC (`/sap/bc/soap/rfc`) üzerinden okur.
//!
//! Yalnızca okuma vardır: SAP'ye yazan bir fonksiyon çağrılmaz.

pub mod mcp;
mod soap;
pub mod tools;

pub use soap::{Caller, Client, Conn, Fields, Params, SapError, Value, AUTH};
