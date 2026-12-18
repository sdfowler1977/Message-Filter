package local.filter;

import android.content.*;
import android.provider.Telephony;
import android.telephony.SmsMessage;

public class Incoming extends BroadcastReceiver {
  public void onReceive(Context c, Intent intent) {
    boolean deliver = Telephony.Sms.Intents.SMS_DELIVER_ACTION.equals(intent.getAction());
    if (!deliver
        && (!Telephony.Sms.Intents.SMS_RECEIVED_ACTION.equals(intent.getAction())
            || Delivery.primary(c))) return;
    PendingResult done = goAsync();
    final android.os.PowerManager.WakeLock awake = DispatchJob.hold(c.getApplicationContext());
    new Thread(
            () -> {
              try {
                Core.init(c);
                SmsMessage[] parts = Telephony.Sms.Intents.getMessagesFromIntent(intent);
                StringBuilder b = new StringBuilder();
                for (SmsMessage part : parts) b.append(part.getDisplayMessageBody());
                Core.receive(
                    c,
                    parts[0].getOriginatingAddress(),
                    b.toString(),
                    System.currentTimeMillis(), // arrival time, the same clock the system inbox and sent messages use
                    "SMS",
                    true,
                    deliver,
                    intent.getIntExtra("subscription", -1));
              } catch (Exception e) {
                Core.error(c, e);
              } finally {
                DispatchJob.release(awake);
                done.finish();
              }
            })
        .start();
  }
}
