//! The copy of a returned value (ADR 0030): the host reads the value a script returned, once,
//! into plain data, or refuses it with a reason. The walk is done here, through the engine's
//! API, not in the script's interpreter: it runs at the speed of the host and it holds no
//! second tree of objects in the script's heap.
//!
//! The walk is part of the call: it is counted against the same time limit and the same size
//! limit as the script, and the getters it invokes are interrupted like any script code.

use super::engine::{MEMORY_LIMIT, State};
use rquickjs::{Atom, Ctx, Function, Object, Value};
use serde_json::{Map, Number, Value as Json};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// The hash of an atom's number: an atom hashes as one 32-bit number, so a single multiply
/// spreads it (the default hash is made to resist chosen keys, and these are not chosen).
#[derive(Default)]
struct AtomHasher(u64);

impl Hasher for AtomHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }

    fn write_u32(&mut self, number: u32) {
        self.0 = u64::from(number).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

/// How many levels a returned value may nest.
const MAX_DEPTH: usize = 64;
/// The time and fault checks are made once every this many values.
const POLL: u32 = 128;
/// How many key names are kept to be read once for all the objects that share them.
const KEYS_KEPT: usize = 4096;

/// Why the walk did not give a value.
pub(crate) enum Stop {
    /// The value is refused, with the reason the script's author reads.
    Refuse(&'static str),
    /// The value holds a text that is not Unicode (an unpaired surrogate): it has no JSON text
    /// the host reads back, and the call fails as a script failure.
    Script(&'static str),
    /// The engine raised an exception: a getter threw, or the call was interrupted.
    Raise(rquickjs::Error),
    /// The call is over (out of time, out of size, a fault of a request): the state says why.
    Halt,
}

impl From<rquickjs::Error> for Stop {
    fn from(error: rquickjs::Error) -> Stop {
        Stop::Raise(error)
    }
}

struct Walk<'a, 'js> {
    ctx: &'a Ctx<'js>,
    /// `Object.prototype`, given by the prelude, which took it before the script ran.
    plain: &'a Object<'js>,
    /// `Array.isArray`, given by the prelude: it sees through a proxy, as the check of a
    /// script's own code does.
    is_array: &'a Function<'js>,
    length: Atom<'js>,
    state: &'a State,
    /// The names read so far, by atom: an object of a list holds the same few names as the
    /// one before it, and a name is read from the engine once.
    names: HashMap<Atom<'js>, String, BuildHasherDefault<AtomHasher>>,
    /// The size of the JSON text of what was read so far.
    size: usize,
    steps: u32,
    /// A text was not Unicode: it is not kept, the walk goes on, and the call fails at its end
    /// unless the walk found a refusal first.
    unreadable: bool,
}

/// Reads `value` into plain data.
pub(crate) fn copy<'js>(
    ctx: &Ctx<'js>,
    state: &State,
    plain: &Object<'js>,
    is_array: &Function<'js>,
    value: Value<'js>,
) -> Result<Json, Stop> {
    let length = Atom::from_str(ctx.clone(), "length")?;
    let mut walk =
        Walk { ctx, plain, is_array, length, state, names: HashMap::default(), size: 0, steps: 0, unreadable: false };
    let copied = walk.node(value, 0)?;
    if walk.unreadable {
        return Err(Stop::Script("a text holds an unpaired surrogate"));
    }
    Ok(copied)
}

impl<'js> Walk<'_, 'js> {
    /// Accounts for `bytes` of text. Past the size of the heap nothing more is read, as a value
    /// of that size was never held by the script.
    fn grow(&mut self, bytes: usize) -> Result<(), Stop> {
        self.size = self.size.saturating_add(bytes);
        if self.size > MEMORY_LIMIT {
            self.state.overflow();
            return Err(Stop::Halt);
        }
        Ok(())
    }

    fn node(&mut self, value: Value<'js>, depth: usize) -> Result<Json, Stop> {
        self.steps = self.steps.wrapping_add(1);
        if self.steps.is_multiple_of(POLL) && self.state.over() {
            return Err(Stop::Halt);
        }
        if depth > MAX_DEPTH {
            return Err(Stop::Refuse("the value nests too deep, or holds a cycle"));
        }
        if let Some(b) = value.as_bool() {
            self.grow(5)?;
            return Ok(Json::Bool(b));
        }
        if let Some(i) = value.as_int() {
            self.grow(11)?;
            return Ok(Json::from(i));
        }
        if let Some(f) = value.as_float() {
            self.grow(24)?;
            return number(f);
        }
        if let Some(s) = value.as_string() {
            let text = self.text(s.to_string())?;
            self.grow(text.len() + 2)?;
            return Ok(Json::String(text));
        }
        if value.is_undefined() {
            return Err(Stop::Refuse("a value is undefined"));
        }
        if value.is_symbol() {
            return Err(Stop::Refuse("a value is a symbol"));
        }
        if value.is_big_int() {
            return Err(Stop::Refuse("a value is a BigInt"));
        }
        if value.is_null() {
            self.grow(4)?;
            return Ok(Json::Null);
        }
        let Some(object) = value.as_object() else {
            return Err(Stop::Refuse("the value could not be read"));
        };
        if object.is_function() {
            return Err(Stop::Refuse("a value is a function"));
        }
        // A proxy is asked through `Array.isArray`, which looks at its target; any other
        // object is checked by its class, which costs nothing.
        let array = if object.is_proxy() {
            self.is_array.call::<_, bool>((object.clone(),))?
        } else {
            object.is_array()
        };
        if array {
            return self.array(object, depth);
        }
        self.record(object, depth)
    }

    /// A text read from the engine. A text that is not Unicode is noted and given as empty.
    fn text(&mut self, read: rquickjs::Result<String>) -> Result<String, Stop> {
        match read {
            Err(rquickjs::Error::Utf8(_)) => {
                self.unreadable = true;
                Ok(String::new())
            }
            other => Ok(other?),
        }
    }

    /// The name of a property, read from the engine the first time it is met.
    fn name(&mut self, atom: Atom<'js>) -> Result<String, Stop> {
        if let Some(name) = self.names.get(&atom) {
            return Ok(name.clone());
        }
        let name = self.text(atom.to_string())?;
        if self.names.len() < KEYS_KEPT && !self.unreadable {
            self.names.insert(atom, name.clone());
        }
        Ok(name)
    }

    fn array(&mut self, array: &Object<'js>, depth: usize) -> Result<Json, Stop> {
        self.grow(2)?;
        let mut items = Vec::new();
        let mut i: u32 = 0;
        // The length is read again at each step, as a loop over `v.length` does: an array that
        // changes while it is read gives the elements read.
        loop {
            let length: Value<'js> = array.get(self.length.clone())?;
            let Some(length) = length.as_number() else {
                return Err(Stop::Refuse("the value could not be read"));
            };
            if f64::from(i) >= length {
                break;
            }
            self.grow(1)?;
            let element: Value<'js> = array.get(i)?;
            items.push(self.node(element, depth + 1)?);
            i += 1;
        }
        Ok(Json::Array(items))
    }

    fn record(&mut self, object: &Object<'js>, depth: usize) -> Result<Json, Stop> {
        let proto = object.get_prototype();
        if proto.is_some() && proto.as_ref() != Some(self.plain) {
            return Err(self.not_plain());
        }
        self.grow(2)?;
        let props = object.props::<Atom, Value>();
        let mut entries = Vec::with_capacity(props.len());
        for entry in props {
            let (atom, value) = entry?;
            let key = self.name(atom)?;
            self.grow(key.len() + 3)?;
            entries.push((key, self.node(value, depth + 1)?));
        }
        // Built in one step: the map sorts the entries once instead of searching at each insert.
        Ok(Json::Object(Map::from_iter(entries)))
    }

    /// The refusal of an object that is not plain, or the exception a prototype trap raised.
    fn not_plain(&self) -> Stop {
        if self.ctx.has_exception() {
            Stop::Raise(self.ctx.throw(self.ctx.catch()))
        } else {
            Stop::Refuse("a value is not plain data (a Promise, a class instance, a Date...)")
        }
    }
}

/// A number as `JSON.stringify` writes it and a JSON reader reads it back: a whole number is
/// an integer, and -0 is 0.
fn number(f: f64) -> Result<Json, Stop> {
    if !f.is_finite() {
        return Err(Stop::Refuse("a number is not finite"));
    }
    if f.fract() == 0.0 {
        // Below 2^53 every whole number is written with all its digits.
        if f.abs() < 9_007_199_254_740_992.0 {
            return Ok(Json::from(f as i64));
        }
        // Above, `JSON.stringify` writes the shortest digits that read back as the same number,
        // padded with zeros, as Rust's `Display` does; a reader keeps them when they fit.
        let digits = f.to_string();
        if let Ok(n) = digits.parse::<u64>() {
            return Ok(Json::from(n));
        }
        if let Ok(n) = digits.parse::<i64>() {
            return Ok(Json::from(n));
        }
    }
    Ok(Number::from_f64(f).map_or(Json::Null, Json::Number))
}

#[cfg(test)]
mod tests {
    use super::number;
    use serde_json::Value as Json;

    /// The number as a JSON reader reads the text `JSON.stringify` writes for it.
    fn read(text: &str) -> Json {
        serde_json::from_str(text).expect("json")
    }

    #[test]
    fn numbers_read_as_json_stringify_writes_them() {
        for (f, written) in [
            (0.0, "0"),
            (-0.0, "0"),
            (42.0, "42"),
            (-42.0, "-42"),
            (1.5, "1.5"),
            (9_007_199_254_740_991.0, "9007199254740991"),
            (-9_007_199_254_740_991.0, "-9007199254740991"),
            (2f64.powi(53), "9007199254740992"),
            (2f64.powi(60), "1152921504606847000"),
            (-(2f64.powi(60)), "-1152921504606847000"),
            (2f64.powi(63), "9223372036854776000"),
            (-(2f64.powi(63)), "-9223372036854776000"),
            (2f64.powi(64), "18446744073709552000"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (-1e300, "-1e+300"),
        ] {
            assert_eq!(number(f).ok(), Some(read(written)), "{f}");
        }
    }
}
