package local.filter;

import android.app.*;
import android.content.*;
import android.os.Bundle;

public class Action extends BroadcastReceiver {
  public void onReceive(Context c, Intent intent) {
    Core.init(c);
    long id = intent.getLongExtra("row", -1);
    try {
      String act = intent.getAction();
      if ("Reply".equals(act)) {
        Bundle res = RemoteInput.getResultsFromIntent(intent);
        CharSequence txt = res == null ? null : res.getCharSequence("reply_text");
        String sender = intent.getStringExtra("sender");
        if (txt != null && txt.length() > 0 && sender != null && !sender.isEmpty()) {
          Delivery.sendNow(c, sender, txt.toString());
        }
      } else if ("Trust".equals(act)) {
        Core.rule(Core.a("Trust", Core.row(id).getString(0), 0));
      }
      Core.mark(c, id, true);
      c.getSystemService(NotificationManager.class).cancel((int) id);
      Core.refresh(c);
    } catch (Exception e) {
      Core.error(c, e);
    }
  }
}
