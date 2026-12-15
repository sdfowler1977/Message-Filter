package local.filter;

import static local.filter.Core.*;

import android.content.Context;
import com.google.mlkit.genai.common.GenAiException;
import java.util.concurrent.*;
import org.json.*;

// One record per review attempt. No addresses, model text, message bodies,
// credentials or prompts are included in diagnostics.
final class ReviewRun {
  private static final ExecutorService peerLane = Executors.newSingleThreadExecutor();
  final String mode, connection, binding;
  final boolean device, send;
  String local, peer;
  int code;
  long delay;
  String issue="", serverIssue="";
  ReviewRun(String route, String previousDevice, String previousPeer, String authorization) {
    device=Smart.allowed("deviceIntent");
    connection=Models.connection();
    mode=route;
    // A null binding is used only for the built-in sample buttons.
    binding=authorization;
    send=!connection.isEmpty() && authorized();
    local=previousDevice;
    peer=previousPeer;
  }

  JSONObject plan(boolean failed) throws Exception {
    return (JSONObject) invoke("automatic_plan","mode",mode,"authorized",send,
        "localOnly",get("mode").equals("local"),"intent",local,"peer",peer,
        "failed",failed,"device",device);
  }

  private boolean authorized() {
    return binding==null || (!binding.isEmpty() && binding.equals(get("routeId"))
        && !mode.isEmpty() && mode.equals(Models.autoRoute()) && Smart.allowed("smart")
        && (Smart.visible || Smart.allowed("backgroundAI")));
  }

  private String server(String body,Boolean prior) throws Exception {
    if (!authorized() || connection.isEmpty() || !connection.equals(Models.connection()))
      throw new IllegalStateException();
    if (!Smart.allowed("conversation")) prior=null;
    String id=get("preferred");
    String prompt=(String)invoke("peer_prompt","body",body,"replied",prior);
    String raw=Models.request(id,get("model"+id),on("responses"),prompt,true,connection);
    String label=(String)invoke("peer_label","answer",raw);
    if (label.isEmpty()) throw new IllegalArgumentException("Unrecognized response");
    return label;
  }

  private void deviceFailure(Throwable failure) {
    code=-1;
    for (Throwable t=failure; t!=null; t=t.getCause()) {
      if (t instanceof GenAiException) {
        GenAiException error=(GenAiException)t;
        code=error.getErrorCode();
        if (error.getRetryDelay()!=null) delay=Math.max(0,error.getRetryDelay().toMillis());
        break;
      }
      if (t instanceof IllegalStateException) code=-3;
    }
    issue="AICore "+(code>=0 ? "error "+code : "unavailable");
    if (code==30) issue="AICore blocked in background (30)";
    if (code==27 || code==28)
      p.edit().putLong("aiQuotaUntil",System.currentTimeMillis()+(delay>0?delay:3600000)).apply();
  }

  void execute(Context c,String body,Boolean prior) throws Exception {
    JSONObject first=plan(false);
    Future<String> remote=null;
    if (first.getBoolean("peer"))
      remote=peerLane.submit(() -> server(body,prior));
    if (first.getBoolean("device")) {
      long cooldown=p.getLong("aiQuotaUntil",0)-System.currentTimeMillis();
      if (cooldown>0) {
        code=27; delay=cooldown; issue="AICore quota cooldown";
      } else {
        try {local=Smart.predict(c,body,prior);}
        catch (Exception e) {deviceFailure(e);}
      }
    }
    if (remote==null && plan(!issue.isEmpty()).getBoolean("peer"))
      remote=peerLane.submit(() -> server(body,prior));
    if (remote!=null) {
      try {peer=remote.get(65,TimeUnit.SECONDS);}
      catch (Exception e) {
        remote.cancel(true);
        Throwable cause=e.getCause()==null?e:e.getCause();
        String detail=cause.getMessage();
        if (detail!=null && detail.matches("(Server|OpenAI|Anthropic) HTTP [0-9]{3} .*"))
          serverIssue=detail.split(" · ")[0];
        else if (cause instanceof IllegalArgumentException) serverIssue="Server answer unclear";
        else serverIssue="Server unavailable ("+cause.getClass().getSimpleName()+")";
        if (code==0 || code==30) code=-2;
      }
    }
  }

  JSONObject decision(JSONArray row,Boolean prior) throws Exception {
    return (JSONObject)invoke("screen","message",row,"replied",prior,"intent",local,"peer",peer);
  }

  boolean pending() {
    if (!serverIssue.isEmpty()) return true;
    return !issue.isEmpty() && (peer.isEmpty() || peer.equals("UNSURE") || mode.equals("both"));
  }

  JSONObject retry(int attempt) throws Exception {
    return (JSONObject)invoke("automatic_retry","code",code,"attempt",attempt,"delay",delay);
  }

  String summary() {
    String result=!issue.isEmpty()?issue:local.isEmpty()?"AICore off":"AICore "+local;
    if (!peer.isEmpty()) result+=" · Server "+peer;
    if (!serverIssue.isEmpty()) result+=" · "+serverIssue;
    return result;
  }
}
