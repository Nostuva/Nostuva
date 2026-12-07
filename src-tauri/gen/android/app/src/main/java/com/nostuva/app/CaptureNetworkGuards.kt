package com.nostuva.app

import android.webkit.WebView
import android.util.Log
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONObject
import org.json.JSONTokener

internal object CaptureNetworkGuards {
  const val PREFLIGHT_URL = "https://preflight.nostuva.invalid/"
  const val PREFLIGHT_HTML = "<!doctype html><title></title>"
  @Volatile private var verified = false
  @Volatile private var rejected = false

  fun supported(): Boolean = !rejected && WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)

  fun verified(): Boolean = verified && !rejected

  fun reject() { rejected = true }

  fun accept(result: String?): Boolean? {
    val passed = try {
      val report = JSONObject(JSONTokener(result ?: "null").nextValue() as String)
      val accepted = report.getBoolean("verified") && report.getJSONArray("failures").length() == 0
      Log.i("NostuvaLinkCapture", "network_guard verified=$accepted failures=${report.getJSONArray("failures")}")
      accepted
    } catch (error: Exception) {
      Log.w("NostuvaLinkCapture", "Could not verify capture network guards", error)
      return null
    }
    if (passed) verified = true else rejected = true
    return passed
  }

  fun inspect(view: WebView, completed: (String?) -> Unit) {
    try { view.evaluateJavascript(VERIFY) { result -> completed(result) } }
    catch (error: Exception) {
      Log.w("NostuvaLinkCapture", "Could not inspect capture network guards", error)
      completed(null)
    }
  }

  fun install(view: WebView) {
    check(supported())
    WebViewCompat.addDocumentStartJavaScript(view, SCRIPT, setOf("*"))
  }

  private const val SCRIPT = """
    (() => {
      'use strict';
      const defineProperty = Object.defineProperty;
      const prototypeOf = Object.getPrototypeOf;
      const hasOwn = Object.prototype.hasOwnProperty;
      const invoke = Reflect.apply;
      const toString = String;
      const lowerCase = String.prototype.toLowerCase;
      const includes = Array.prototype.includes;
      function freeze(object, name, value) {
        if (!object) return;
        try { defineProperty(object, name, { value, writable: false, configurable: false }); } catch (_) {}
      }
      function replace(object, name, value) {
        if (!object) return;
        freeze(object, name, value);
        for (let prototype = prototypeOf(object); prototype; prototype = prototypeOf(prototype)) {
          if (invoke(hasOwn, prototype, [name])) {
            freeze(prototype, name, value);
          }
        }
      }
      function disable(object, name) { replace(object, name, undefined); }
      function protectDocument(realm) {
        const documentPrototype = realm.Document && realm.Document.prototype;
        const noWrite = function () {};
        const noOpen = function () { return this; };
        for (const object of [realm.document, documentPrototype]) {
          replace(object, 'write', noWrite);
          replace(object, 'writeln', noWrite);
          replace(object, 'open', noOpen);
        }
        const registryPrototype = realm.CustomElementRegistry && realm.CustomElementRegistry.prototype;
        const nativeDefine = registryPrototype && registryPrototype.define;
        if (typeof nativeDefine !== 'function') return;
        const Unsupported = realm.DOMException;
        const Invalid = realm.TypeError;
        const frames = ['iframe', 'frame', 'frameset', 'object', 'embed', 'fencedframe', 'portal'];
        const guardedDefine = function (name, constructor, options) {
          let normalized;
          if (options !== undefined && options !== null) {
            if (typeof options !== 'object' && typeof options !== 'function') throw new Invalid('Element definition options must be a dictionary');
            const extension = options.extends;
            if (extension !== undefined) {
              if (typeof extension === 'symbol') throw new Invalid('Element extension must be a string');
              const type = toString(extension);
              if (invoke(includes, frames, [invoke(lowerCase, type, [])])) {
                throw new Unsupported('Customized frame elements are unavailable in capture views', 'NotSupportedError');
              }
              normalized = { extends: type };
            }
          }
          return invoke(nativeDefine, this, [name, constructor, normalized]);
        };
        replace(registryPrototype, 'define', guardedDefine);
        replace(realm.customElements, 'define', guardedDefine);
      }
      for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebSocket', 'WebSocketStream', 'WebTransport', 'Worker', 'SharedWorker']) {
        disable(window, name);
      }
      disable(navigator, 'serviceWorker');
      disable(navigator.mediaDevices, 'getUserMedia');
      for (const name of ['getUserMedia', 'webkitGetUserMedia', 'mozGetUserMedia', 'msGetUserMedia']) {
        disable(navigator, name);
      }
      protectDocument(window);
    })();
  """

  private const val VERIFY = """
    (() => {
      const failures = [];
      function disabled(object, name) {
        if (!object) return true;
        for (let current = object; current; current = Object.getPrototypeOf(current)) {
          const descriptor = Object.getOwnPropertyDescriptor(current, name);
          if (descriptor && (!('value' in descriptor) || descriptor.value !== undefined || descriptor.writable || descriptor.configurable)) return false;
        }
        return typeof object[name] === 'undefined';
      }
      if (!isSecureContext) failures.push('secure_context');
      for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebSocket', 'WebSocketStream', 'WebTransport', 'Worker', 'SharedWorker']) {
        if (!disabled(window, name)) failures.push(name);
      }
      for (const name of ['serviceWorker', 'getUserMedia', 'webkitGetUserMedia', 'mozGetUserMedia', 'msGetUserMedia']) {
        if (!disabled(navigator, name)) failures.push('navigator.' + name);
      }
      if (!disabled(navigator.mediaDevices, 'getUserMedia')) failures.push('mediaDevices.getUserMedia');
      function immutableFunction(object, name) {
        if (!object) return false;
        const descriptor = Object.getOwnPropertyDescriptor(object, name);
        return !!descriptor && 'value' in descriptor && typeof descriptor.value === 'function' && !descriptor.writable && !descriptor.configurable;
      }
      function noOp(object, name, result) {
        if (!immutableFunction(object, name)) return false;
        try { return Reflect.apply(object[name], null, []) === result; } catch (_) { return false; }
      }
      for (const [object, label] of [[document, 'document'], [window.Document && Document.prototype, 'Document.prototype']]) {
        for (const name of ['write', 'writeln', 'open']) {
          if (!noOp(object, name, name === 'open' ? null : undefined)) failures.push(label + '.' + name);
        }
      }
      let ancestorIndex = 0;
      for (let ancestor = Object.getPrototypeOf(document); ancestor; ancestor = Object.getPrototypeOf(ancestor)) {
        if (window.Document && ancestor === Document.prototype) continue;
        for (const name of ['write', 'writeln', 'open']) {
          if (Object.prototype.hasOwnProperty.call(ancestor, name) && !noOp(ancestor, name, name === 'open' ? null : undefined)) {
            failures.push('document.ancestor[' + ancestorIndex + '].' + name);
          }
        }
        ancestorIndex++;
      }
      for (const [object, label] of [[window.customElements, 'customElements'], [window.CustomElementRegistry && CustomElementRegistry.prototype, 'CustomElementRegistry.prototype']]) {
        let refused = false;
        if (immutableFunction(object, 'define')) {
          try { Reflect.apply(object.define, null, ['nostuva-capture-verification', function () {}, {extends: 'iframe'}]); }
          catch (error) { refused = error && error.name === 'NotSupportedError'; }
        }
        if (!refused) failures.push(label + '.define');
      }
      return JSON.stringify({ verified: failures.length === 0, failures });
    })();
  """
}
