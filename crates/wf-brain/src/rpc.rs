//! JSON-RPC, as Codex and all who speak the Agent Client Protocol write it: both sides ask, and both sides answer.
use crate::talk::Out;
use wf_base::json::Json;
use wf_base::obj;

/// What came. The two sides number their questions each for themselves, so a number says nothing about whose it is.
pub enum Came { Asked { id: Json, method: String, given: Json }, Told { method: String, given: Json }, Answered { id: i64, result: std::result::Result<Json, Json> }, Nothing }

pub struct Rpc { /** Codex leaves the name of the protocol out. */ pub is_named: bool, next: i64 }
impl Rpc {
    pub fn new(is_named: bool) -> Rpc { Rpc { is_named, next: 0 } }
    fn write(&self, j: Json, o: &mut Out) {
        let mut j = j;
        if self.is_named { j.set("jsonrpc", "2.0"); }
        o.write(j);
    }
    pub fn ask(&mut self, method: &str, given: Json, o: &mut Out) -> i64 {
        let id = self.next;
        self.next += 1;
        self.write(obj! { "id": id, "method": method, "params": given }, o);
        id
    }
    pub fn tell(&self, method: &str, given: Json, o: &mut Out) { let j = obj! { "method": method }; self.write(if given.is_null() { j } else { j.with("params", given) }, o); }
    pub fn answer(&self, id: &Json, result: Json, o: &mut Out) { self.write(obj! { "id": id.clone(), "result": result }, o); }
    pub fn refuse(&self, id: &Json, code: i64, why: &str, o: &mut Out) { self.write(obj! { "id": id.clone(), "error": obj! { "code": code, "message": why } }, o); }
    pub fn came(&self, mut j: Json) -> Came {
        let method = j.get("method").str().map(String::from);
        let id = j.remove("id").filter(|i| !i.is_null());
        let given = j.remove("params").unwrap_or_default();
        match (method, id) {
            (Some(method), Some(id)) => Came::Asked { id, method, given },
            (Some(method), None) => Came::Told { method, given },
            // Some give our number back as text.
            (None, Some(id)) => match id.int().or_else(|| id.str().and_then(|s| s.parse().ok())) {
                Some(id) => Came::Answered { id, result: match j.remove("error") { Some(e) if !e.is_null() => Err(e), _ => Ok(j.remove("result").unwrap_or_default()) } },
                None => Came::Nothing,
            },
            (None, None) => Came::Nothing,
        }
    }
}
