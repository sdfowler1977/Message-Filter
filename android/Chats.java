package local.filter;

import android.app.*;
import android.provider.Telephony;
import android.service.notification.*;

public class Chats extends NotificationListenerService {
  public void onNotificationPosted(StatusBarNotification sb) {
    Core.init(this);
    String src = sb.getPackageName();
    Notification n = sb.getNotification();
    if (src.equals(getPackageName()) || (n.flags & Notification.FLAG_GROUP_SUMMARY) != 0) return;
    boolean sms = src.equals(Telephony.Sms.getDefaultSmsPackage(this));
    if (!sms
        && (!Core.on("hub")
            || !Core.on("app:" + src)
            || !Notification.CATEGORY_MESSAGE.equals(n.category))) return;
    String sender = n.extras.getCharSequence(Notification.EXTRA_TITLE, "").toString();
    String body = n.extras.getCharSequence(Notification.EXTRA_TEXT, "").toString();
    if (body.isEmpty()) return;
    if (sms) {
      if (!Notification.CATEGORY_MESSAGE.equals(n.category)) return;
      if (Core.on("dismiss")) cancelNotification(sb.getKey());
      else if (Core.on("mute"))
        Core.io.execute(
            () -> {
              try {
                Boolean prior = Smart.replied(this,sender,sb.getPostTime(),-1);
                if (Smart.classify(Core.a(sender,body),prior,"").getInt("category")==4)
                  cancelNotification(sb.getKey());
              } catch (Exception e) {
                Core.error(this, e);
              }
            });
      return;
    }
    Core.io.execute(
        () -> {
          try {
            Core.receive(this, sender, body, n.when > 0 ? n.when : sb.getPostTime(), src, false);
          } catch (Exception e) {
            Core.error(this, e);
          }
        });
  }
}
