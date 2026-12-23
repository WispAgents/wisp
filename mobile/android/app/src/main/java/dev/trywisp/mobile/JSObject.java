package dev.trywisp.mobile;

import org.json.JSONException;
import org.json.JSONObject;

/** JSON that puts without a checked exception: what it holds here is always fit to hold. */
public class JSObject extends JSONObject {
    public JSObject() {}

    private JSObject(String s) throws JSONException {
        super(s);
    }

    static JSObject fromJSONObject(JSONObject o) throws JSONException {
        return new JSObject(o.toString());
    }

    @Override
    public JSObject put(String k, Object v) {
        try {
            super.put(k, v);
        } catch (JSONException e) {
            throw new IllegalArgumentException(e);
        }
        return this;
    }

    @Override
    public JSObject put(String k, boolean v) {
        return put(k, (Object) v);
    }

    @Override
    public JSObject put(String k, int v) {
        return put(k, (Object) v);
    }

    @Override
    public JSObject put(String k, long v) {
        return put(k, (Object) v);
    }
}
