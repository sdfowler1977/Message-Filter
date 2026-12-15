package local.filter;

import static local.filter.Core.*;

import android.os.*;
import android.telecom.*;
import java.util.concurrent.atomic.AtomicBoolean;
import org.json.*;

public final class Screen extends CallScreeningService {
  public void onScreenCall(Call.Details details) {
    if (details.getCallDirection() != Call.Details.DIRECTION_INCOMING) return;
    Handler main = new Handler(Looper.getMainLooper());
    AtomicBoolean responded = new AtomicBoolean();
    Runnable allow =
        () -> {
          if (responded.compareAndSet(false, true))
            respondToCall(details, new CallResponse.Builder().build());
        };
    main.postDelayed(allow, 3200);
    new Thread(
            () -> {
              try {
                init(this);
                String phone =
                    details.getHandle() == null ? "" : details.getHandle().getSchemeSpecificPart();
                boolean failed =
                    Build.VERSION.SDK_INT >= 30
                        && details.getCallerNumberVerificationStatus()
                            == android.telecom.Connection.VERIFICATION_STATUS_FAILED;
                JSONObject result =
                    (JSONObject)
                        invoke(
                            "call",
                            "number",
                            phone,
                            "rules",
                            query(
                                "SELECT kind,value,category FROM rules WHERE kind IN"
                                    + " ('Trust','Calls') ORDER BY id"),
                            "verificationFailed",
                            failed);
                String action = result.getString("action");
                CallResponse.Builder b = new CallResponse.Builder();
                if (action.equals("Reject"))
                  b.setDisallowCall(true).setRejectCall(true).setSkipCallLog(false);
                else if (action.equals("Silence")) b.setSilenceCall(true);
                CallResponse response = b.build();
                main.post(
                    () -> {
                      if (responded.compareAndSet(false, true)) {
                        main.removeCallbacks(allow);
                        respondToCall(details, response);
                        p.edit()
                            .putString(
                                "lastCall",
                                new java.util.Date()
                                    + " · "
                                    + result.optString("area", "Other")
                                    + " · "
                                    + action
                                    + " · "
                                    + result.optString("reason"))
                            .apply();
                      }
                    });
              } catch (Throwable e) {
                main.post(allow);
              }
            },
            "Screening")
        .start();
  }
}
