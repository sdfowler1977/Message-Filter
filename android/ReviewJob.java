package local.filter;

import static local.filter.Core.*;

import android.app.*;
import android.app.job.*;
import android.content.*;
import android.os.*;
import java.util.*;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.*;

// Delivery writes the classification and pending work in one transaction.
// JobScheduler owns background execution. Requests contain no SMS or API keys.
public final class ReviewJob extends JobService {
  private static final int WORK=2817, PROBE=2818, NOTICE=45561;
  private static final ExecutorService lane=Executors.newSingleThreadExecutor();
  private static final String PENDING=" FROM decisions d JOIN messages m ON m.id=d.message_id"
      + " WHERE d.pending=1 AND m.seen=0 AND m.archived=0";
  private static volatile JobParameters running;
  private volatile JobParameters testing;
  private static volatile long nextAt;
  private static final Handler main=new Handler(Looper.getMainLooper());

  private static String stamp() {
    return java.text.DateFormat.getTimeInstance(java.text.DateFormat.MEDIUM).format(new Date());
  }

  static boolean enabled() {
    return Smart.allowed("smart") && (Smart.allowed("deviceIntent") || !Models.autoRoute().isEmpty());
  }

  static String state(Context c) {
    boolean exempt=c.getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(c.getPackageName());
    String count="?";
    try {count=query("SELECT count(*)"+PENDING).getJSONArray(0).getString(0);}
    catch (Exception ignored) {}
    String mode=Models.autoRoute();
    String status=!enabled()?"Review off":!Smart.allowed("backgroundAI")?"When open only":"Background review on";
    return status+" · "+count+" pending\nBattery exemption · "+(exempt?"yes":"no")
        +"\nSecond model · "+(mode.isEmpty()?"off":mode.equals("both")?"parallel":"fallback")
        +"\n"+(get("aiStatus").isEmpty()?"No automatic checks yet":get("aiStatus"))
        +(get("probeStatus").isEmpty()?"":"\n\n"+get("probeStatus"));
  }

  static void status(Context c,String value,boolean warning) {
    p.edit().putString("aiStatus",stamp()+" · "+value).apply();
    if (!warning) {
      try {
        if (query("SELECT 1"+PENDING+" LIMIT 1").length()==0)
          c.getSystemService(NotificationManager.class).cancel("reviews",NOTICE);
      } catch (Exception ignored) {}
    }
    if (warning && Smart.allowed("reviewAlerts")) {
      NotificationManager nm=c.getSystemService(NotificationManager.class);
      try {
        nm.createNotificationChannel(new NotificationChannel("review-health","AI review status",
            NotificationManager.IMPORTANCE_LOW));
        PendingIntent open=PendingIntent.getActivity(c,NOTICE,new Intent(c,Panel.class)
            .setAction("local.filter.REVIEWS"),PendingIntent.FLAG_UPDATE_CURRENT|PendingIntent.FLAG_IMMUTABLE);
        nm.notify("reviews",NOTICE,new Notification.Builder(c,"review-health")
            .setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle("Spam Denied · review delayed")
            .setContentText(value).setStyle(new Notification.BigTextStyle().bigText(value))
            .setOnlyAlertOnce(true).setAutoCancel(true).setContentIntent(open).build());
      } catch (RuntimeException unavailable) {
        p.edit().putString("aiStatus",stamp()+" · "+value+" · Alert unavailable").apply();
      }
    }
  }

  static void wake(Context c) {
    if (!enabled()) return;
    scheduleIfNeeded(c);
    if (Smart.visible) lane.execute(() -> {
      if (!Smart.visible || !enabled()) return;
      try {process(c,null);} catch(Exception e) {problem(c);}
      finally {scheduleIfNeeded(c);}
    });
  }

  static void scheduleIfNeeded(Context context) {
    Context c=context.getApplicationContext();
    // Keep the receiver's goAsync lifetime until Android accepts the job.
    if (Looper.myLooper()==Looper.getMainLooper()) io.execute(() -> schedule(c));
    else schedule(c);
  }

  private static synchronized void schedule(Context c) {
      try {
        if (running!=null) return;
        JobScheduler jobs=c.getSystemService(JobScheduler.class);
        if (!enabled() || !Smart.allowed("backgroundAI")) {
          jobs.cancel(WORK); nextAt=0; return;
        }
        JSONArray rows=query("SELECT d.due"+PENDING+" AND d.due>=0 ORDER BY d.due LIMIT 1");
        if (rows.length()==0) {jobs.cancel(WORK); nextAt=0; return;}
        long due=rows.getJSONArray(0).getLong(0);
        long now=System.currentTimeMillis();
        if (jobs.getPendingJob(WORK)!=null && (nextAt==due || nextAt>0 && nextAt<due)) return;
        if (submit(c,WORK,Math.max(0,due-now),new PersistableBundle())) nextAt=due;
        else status(c,"Android declined scheduling. Review still pending.",true);
      } catch (Exception error) {problem(c);}
  }

  // Request urgent execution for new messages. Delayed retries keep their
  // original deadline. If Android has no expedited quota, register normal work.
  private static boolean submit(Context c,int id,long wait,PersistableBundle args) {
    JobScheduler jobs=c.getSystemService(JobScheduler.class);
    ComponentName service=new ComponentName(c,ReviewJob.class);
    if (wait==0 && Build.VERSION.SDK_INT>=31) {
      try {
        JobInfo urgent=new JobInfo.Builder(id,service).setExtras(args).setPersisted(id==WORK)
            .setExpedited(true).build();
        if (jobs.schedule(urgent)==JobScheduler.RESULT_SUCCESS) return true;
      } catch (RuntimeException unsupported) {
        // Manufacturer restrictions can also prevent an expedited request.
      }
    }
    if (id==PROBE) wait=Math.max(0,args.getLong("after")-SystemClock.elapsedRealtime());
    JobInfo normal=new JobInfo.Builder(id,service).setExtras(args).setPersisted(id==WORK)
        .setMinimumLatency(wait).setOverrideDeadline(wait+3000).build();
    return jobs.schedule(normal)==JobScheduler.RESULT_SUCCESS;
  }

  private static void problem(Context c) {
    status(c,"Review interrupted. Local filtering is active. Check pending reviews.",true);
  }

  static void test(Activity activity,String mode,boolean reply) throws Exception {
    if (!Smart.allowed("deviceIntent")) throw new Exception("Enable AICore review first");
    if (!mode.isEmpty() && Models.connection().isEmpty()) throw new Exception("Set up a preferred model in Models");
    PersistableBundle args=new PersistableBundle();
    args.putString("mode",mode);
    args.putBoolean("reply",reply);
    args.putLong("after",SystemClock.elapsedRealtime()+10000);
    if (!submit(activity,PROBE,0,args))
      throw new Exception("Android declined the background test");
    p.edit().putString("probeStatus","Test queued · "+stamp()+" · waiting for Android").apply();
    activity.moveTaskToBack(true);
  }

  private static String phase(Context c) {
    if (Smart.visible) return "app open";
    if (c.getSystemService(KeyguardManager.class).isDeviceLocked()) return "locked";
    return c.getSystemService(PowerManager.class).isInteractive() ? "background" : "screen off";
  }

  static void foregroundTest(Context c,boolean reply) {
    Context app=c.getApplicationContext();
    lane.execute(() -> {
      try {probe(app,"both",null,reply);}
      catch (Exception e) {probeStatus("Test unavailable · "+e.getClass().getSimpleName());}
    });
  }

  private static void probe(Context c,String mode,JobParameters job,boolean reply) throws Exception {
    String start=phase(c);
    if (job!=null && Smart.visible) {probeStatus("Open too soon · repeat the test with the app minimized");return;}
    if (!Smart.allowed("deviceIntent")) {probeStatus("AICore disabled");return;}
    JSONArray samples=(JSONArray)invoke("samples");
    JSONObject sample=null;
    for(int i=0;i<samples.length();i++) if (samples.getJSONObject(i).getString("title").equals(reply?"Follow-up":"No keyword"))
      sample=samples.getJSONObject(i);
    if (sample==null) throw new IllegalStateException();
    JSONArray msg=a(sample.getString("sender"),sample.getString("body"));
    ReviewRun run=new ReviewRun(mode,"","",null);
    long began=SystemClock.elapsedRealtime();
    probeStatus("Starting · "+start);
    run.execute(c,msg.getString(1),false);
    if (job!=null && ((ReviewJob)c).testing!=job) return;
    JSONObject result=run.decision(msg,false);
    String end=phase(c);
    probeStatus((reply?"follow-up":"pitch")+" · "+(mode.isEmpty()?"device":mode)+" · "+start+" → "+end+" · "+(SystemClock.elapsedRealtime()-began)+" ms\n"
        +run.outcome(0,start).getString("summary")+" · "+result.getString("name"));
  }

  // Only built-in synthetic test metadata goes to logcat.
  private static void probeStatus(String report) {
    String summary="Test "+stamp()+" · "+report;
    p.edit().putString("probeStatus",summary).apply();
    android.util.Log.i("SpamDeniedProbe",summary.replace('\n',' '));
  }

  private static void process(Context app, JobParameters job) throws Exception {
    long until=SystemClock.elapsedRealtime()+120000;
    while (enabled() && SystemClock.elapsedRealtime()<until) {
      if (job!=null && running!=job) return;
      boolean foreground=Smart.visible;
      if (!foreground && (job==null || !Smart.allowed("backgroundAI"))) return;
      JSONArray next=query("SELECT m.sender,m.body,m.category,m.stamp,m.source,m.reason,m.id,d.past,"
          +"d.tries,d.intent,d.peer,d.route"+PENDING
          +" AND d.due<=?"+(foreground?"":" AND d.due>=0")+" ORDER BY d.due,m.id LIMIT 1",
          Long.toString(System.currentTimeMillis()));
      if(next.length()==0) return;
      JSONArray row=next.getJSONArray(0);
      long id=row.getLong(6);
      Boolean prior=row.getInt(7)<0 || !Smart.allowed("conversation") ? null : row.getInt(7)==1;
      String binding=row.optString(11);
      String mode=!binding.isEmpty() && binding.equals(get("routeId")) ? Models.autoRoute() : "";
      if (mode.isEmpty() && !Smart.allowed("deviceIntent")) {
        db.execSQL("UPDATE decisions SET pending=0,detail='Review disabled' WHERE message_id=?",new Object[]{id});
        DispatchJob.finishMessage(app,id);continue;
      }
      ReviewRun run=new ReviewRun(mode,row.optString(9),row.optString(10),binding);
      String phase=phase(app);
      run.execute(app,row.getString(1),prior);
      if ((job!=null && running!=job) || !enabled()) return;
      if (prior!=null && !Smart.allowed("conversation")) continue;
      if (!Smart.visible && !Smart.allowed("backgroundAI")) return;
      if (!mode.isEmpty() && (!mode.equals(Models.autoRoute()) || !binding.equals(get("routeId")))) continue;
      JSONObject result=run.decision(row,prior);
      int tries=row.getInt(8);
      JSONObject outcome=run.outcome(tries,phase);
      boolean pending=outcome.getBoolean("pending");
      long wait=outcome.getLong("wait");
      long due=wait<0?-1:wait==0?0:System.currentTimeMillis()+wait;
      String note=outcome.getString("note");
      int category=result.getInt("category");
      boolean holding=query("SELECT id FROM delivery WHERE id=?",String.valueOf(id)).length()>0;
      if(holding && (pending || (run.local.isEmpty()&&run.peer.isEmpty()))){
        result.put("category",row.getInt(2)).put("reason",row.getString(5)+" · AI unavailable, local decision");
        category=row.getInt(2);pending=false;wait=0;
      }
      ContentValues values=new ContentValues();
      values.put("category",category);
      values.put("reason",result.getString("reason"));
      int changed;
      db.beginTransaction();
      try {
        changed=db.update("messages",values,"id=? AND reason=? AND category=? AND seen=0 AND archived=0 AND id IN (SELECT message_id FROM decisions WHERE pending=1)",
            new String[]{Long.toString(id),row.getString(5),row.getString(2)});
        if (changed==1) db.execSQL("UPDATE decisions SET pending=?,intent=?,peer=?,tries=?,due=?,detail=?"
            +" WHERE message_id=?",new Object[]{pending?1:0,run.local,run.peer,tries+1,due,note,id});
        else db.execSQL("UPDATE decisions SET pending=0,detail='Changed during review' WHERE message_id=?",
            new Object[]{id});
        db.setTransactionSuccessful();
      } finally {db.endTransaction();}
      if (holding) DispatchJob.finishMessage(app,id);
      if (changed==1) {
        if (category==4) app.getSystemService(NotificationManager.class).cancel((int)id);
        status(app,note,pending);
        refresh(app);
      }
      if (wait<0 && Smart.visible) return;
    }
  }

  public boolean onStartJob(JobParameters job) {
    init(this);
    boolean test=job.getJobId()==PROBE;
    if (test) testing=job;
    else {running=job;nextAt=0;}
    Runnable begin=() -> lane.execute(() -> {
      if ((test?testing:running)!=job) return;
      boolean ok=true;
      try {if (test) probe(this,job.getExtras().getString("mode",""),job,job.getExtras().getBoolean("reply"));else process(this,job);}
      catch (Exception failed) {
        ok=false;
        if(test) probeStatus("Test unavailable · "+failed.getClass().getSimpleName());
        else problem(this);
      }
      final boolean retry=!test && !ok;
      main.post(() -> {
        if ((test?testing:running)!=job) return;
        if(test) testing=null;else running=null;
        jobFinished(job,retry);
        if(!test && !retry) scheduleIfNeeded(this);
      });
    });
    // Only the synthetic probe waits for the app to leave the foreground.
    long delay=test ? job.getExtras().getLong("after")-SystemClock.elapsedRealtime() : 0;
    if (delay>0) main.postDelayed(begin,delay);
    else begin.run();
    return true;
  }

  public boolean onStopJob(JobParameters job) {
    if(job.getJobId()==PROBE) {testing=null;probeStatus("Android interrupted the test");return false;}
    if(running==job) running=null;
    status(this,"Android interrupted AI review. Work saved for retry.",true);
    return enabled() && Smart.allowed("backgroundAI");
  }
}
