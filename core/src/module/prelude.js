(function (cfgJson) {
  "use strict";
  // This function runs once in a fresh engine, before the module's script. It shapes
  // the sandbox (the globals, the clock), builds the frozen `host` object and keeps
  // everything else private in this closure. Nothing here is reachable by a script
  // once the function has returned.
  var g = globalThis;
  var cfg = JSON.parse(cfgJson);
  var JSONparse = JSON.parse;
  var JSONstringify = JSON.stringify;
  var freeze = Object.freeze;
  var keys = Object.keys;
  var define = Object.defineProperty;
  var isArray = Array.isArray;
  var getProto = Object.getPrototypeOf;
  var objectProto = Object.prototype;
  var RealDate = Date;

  // The host functions of the Rust side: global names that start with __native_.
  var natives = {};
  Object.getOwnPropertyNames(g).forEach(function (k) {
    if (k.indexOf("__native_") === 0) {
      natives[k.slice(9)] = g[k];
      delete g[k];
    }
  });

  // The only clock is the instant the host passes (ADR 0030).
  var pinned = RealDate.parse(cfg.collected_at);
  var PinnedDate = function Date() {
    if (!new.target) {
      return new RealDate(pinned).toString();
    }
    if (arguments.length === 0) {
      return new RealDate(pinned);
    }
    return new RealDate(...arguments);
  };
  PinnedDate.prototype = RealDate.prototype;
  define(PinnedDate, "now", {
    value: function now() { return pinned; },
    writable: true,
    configurable: true
  });
  PinnedDate.parse = RealDate.parse;
  PinnedDate.UTC = RealDate.UTC;
  define(RealDate.prototype, "constructor", { value: PinnedDate, writable: true, configurable: true });
  g.Date = PinnedDate;
  delete Math.random;

  // The engine reports an exhausted heap by throwing an InternalError. The host asks this
  // closure, never the message alone, whether an error is that one: the constructor is
  // removed, so that a script cannot build an error of this kind.
  var InternalErrorProto = g.InternalError.prototype;
  delete g.InternalError;
  delete InternalErrorProto.constructor;
  function isEngineOutOfMemory(e) {
    return e !== null && typeof e === "object" && getProto(e) === InternalErrorProto &&
      e.message === "out of memory";
  }

  g.exports = {};

  var mod = cfg.module;
  var col = cfg.collection;

  function untrusted(text) {
    if (typeof text !== "string") {
      throw new TypeError("host.untrusted takes a string");
    }
    return { untrusted_text: text, provenance: { module: mod, collection: col } };
  }

  function collect(name, parameters) {
    var paramsJson = "";
    if (parameters !== null && typeof parameters === "object" && !isArray(parameters)) {
      var proto = getProto(parameters);
      if (proto === objectProto || proto === null) {
        try {
          var s = JSONstringify(parameters);
          if (typeof s === "string") {
            paramsJson = s;
          }
        } catch (e) {
          paramsJson = "";
        }
      }
    }
    if (typeof natives.collect !== "function") {
      throw new Error("host.collect is not available here");
    }
    var reply = JSONparse(natives.collect(JSONstringify([typeof name === "string" ? name : "", paramsJson])));
    if (reply.fault !== undefined) {
      throw new Error("host.collect: " + reply.fault);
    }
    return reply.answer;
  }

  var host = freeze({
    untrusted: untrusted,
    collect: collect,
    collected_at: cfg.collected_at,
    module: mod,
    collection: col
  });

  // A returned value is read by the host, once, into plain data, or refused with a reason
  // (the copy, in Rust). The native and Object.prototype are taken before the module's
  // script runs, so that nothing the script does to a built-in changes what the host reads.
  var readValue = natives.copy;

  function run(name, inputJson) {
    var fn = g.exports && g.exports[name];
    if (typeof fn !== "function") {
      throw new Error("the script exports no function `" + name + "`");
    }
    var input = JSONparse(inputJson);
    var result = fn.call(undefined, host, input);
    var reason;
    try {
      reason = readValue(result, objectProto, isArray);
    } catch (e) {
      if (isEngineOutOfMemory(e)) {
        throw e;
      }
      reason = "the value could not be read";
    }
    if (reason !== "") {
      // Built as text: an object given to JSON.stringify would meet a toJSON of the script.
      return '{"invalid":' + JSONstringify(reason) + "}";
    }
    return '{"ok":true}';
  }

  function list() {
    var e = g.exports;
    if (e === null || typeof e !== "object") {
      return "[]";
    }
    return JSONstringify(keys(e).filter(function (k) { return typeof e[k] === "function"; }));
  }

  var api = { run: run, list: list, isOutOfMemory: isEngineOutOfMemory };

  if (cfg.test) {
    var registry = [];
    g.test = function test(name, fn) {
      if (typeof name !== "string" || typeof fn !== "function") {
        throw new TypeError("test(name, fn) takes a string and a function");
      }
      registry.push({ name: name, fn: fn });
    };

    var call = function (op, payload) {
      var f = natives[op];
      var reply = JSONparse(f(JSONstringify(payload === undefined ? null : payload)));
      if (reply.fail !== undefined) {
        throw new Error(reply.fail + ": " + reply.message);
      }
      return reply.ok;
    };

    var canon = function (v) {
      if (isArray(v)) {
        return v.map(canon);
      }
      if (v !== null && typeof v === "object") {
        var o = {};
        keys(v).sort().forEach(function (k) {
          define(o, k, { value: canon(v[k]), enumerable: true, writable: true, configurable: true });
        });
        return o;
      }
      return v;
    };

    var t = freeze({
      collect: function collect(collection, input) { return call("t_collect", [collection, input]); },
      answer: function answer(collection, parameters, response) {
        call("t_answer", [collection, parameters, response]);
      },
      requests: function requests() { return call("t_requests", null); },
      manifest: function manifest() { return call("t_manifest", null); },
      equal: function equal(got, want, message) {
        if (JSONstringify(canon(got)) !== JSONstringify(canon(want))) {
          throw new Error((message === undefined ? "values differ" : String(message)) +
            ": expected " + JSONstringify(canon(want)) + ", got " + JSONstringify(canon(got)));
        }
      },
      assert: function assert(condition, message) {
        if (!condition) {
          throw new Error(message === undefined ? "assertion failed" : String(message));
        }
      },
      fail: function fail(message) {
        throw new Error(message === undefined ? "test failed" : String(message));
      }
    });

    api.testNames = function () { return JSONstringify(registry.map(function (r) { return r.name; })); };
    api.runTest = function (index) { registry[index].fn(t); };
  }

  return api;
})
