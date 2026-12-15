package local.filter;

import android.app.*;
import android.content.*;

public class Action extends BroadcastReceiver {
  public void onReceive(Context c, Intent intent) {
    Core.init(c);
    long id = intent.getLongExtra("row", -1);
    try {
      if ("Trust".equals(intent.getAction()))
        Core.rule(Core.a("Trust", Core.row(id).getString(0), 0));
      Core.mark(c, id, true);
      c.getSystemService(NotificationManager.class).cancel((int) id);
      Core.refresh(c);
    } catch (Exception e) {
      Core.error(c, e);
    }
  }
}
