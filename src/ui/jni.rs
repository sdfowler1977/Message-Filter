use super::{dispatch, json, s, V};
use ::jni::{
    objects::{JObject, JString, JValue},
    sys::jstring,
    JNIEnv,
};

#[no_mangle]
pub extern "system" fn Java_local_filter_Panel_dispatch(
    env: JNIEnv,
    panel: JObject,
    input: JString,
) -> jstring {
    bridge(env, panel, input, false)
}
#[no_mangle]
pub extern "system" fn Java_local_filter_DispatchJob_00024Host_dispatch(
    env: JNIEnv,
    panel: JObject,
    input: JString,
) -> jstring {
    bridge(env, panel, input, true)
}
fn bridge(mut env: JNIEnv, panel: JObject, input: JString, work: bool) -> jstring {
    let response = (|| -> super::Result<V> {
        let text: String = env.get_string(&input).map_err(|e| e.to_string())?.into();
        let req: V = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut callback = |effect: V| {
            let result: ::jni::errors::Result<String> = env.with_local_frame(8, |env| {
                let arg = env.new_string(effect.to_string())?;
                let value = env
                    .call_method(
                        &panel,
                        "platform",
                        "(Ljava/lang/String;)Ljava/lang/String;",
                        &[JValue::Object(&arg)],
                    )?
                    .l()?;
                let returned = JString::from(value);
                let text: String = env.get_string(&returned)?.into();
                Ok(text)
            });
            let response: V = serde_json::from_str(&result.map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            if response["error"].is_string() {
                Err(s(&response["error"]).into())
            } else {
                Ok(response["value"].clone())
            }
        };
        if work {
            super::delivery::work(&req, &mut callback)
        } else {
            dispatch(&req, &mut callback)
        }
    })()
    .unwrap_or_else(|e| json!({"error":e}));
    env.new_string(response.to_string())
        .map(|j| j.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
