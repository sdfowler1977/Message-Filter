package local.filter;

import android.app.*;
import android.app.job.*;
import android.content.*;
import android.os.*;
import java.util.concurrent.*;
import org.json.*;
import static local.filter.Core.*;

// Android storage, alarm and telephony boundary. Rust selects the disposition,
// reply permission, rate limits, prompt and accepted output.
public final class DispatchJob extends JobService {
  static final int DELIVERY=3101, REPLY=3102;
  static final ExecutorService sms=Executors.newSingleThreadExecutor();
  static String norm(String n)throws Exception{return (String)invoke("normalize","number",n);}

  static final class Host {
    final Context c;
    Host(Context app){c=app;}
    private native String dispatch(String input);
    Object run(JSONArray action)throws Exception{
      JSONObject packet=j("action",action,"primary",Delivery.primary(c),"hold",p.getBoolean("localJunk",true),
          "strict",on("strictArea"),"override",on("manualOverride"),"sensitive",p.getBoolean("aiSensitive",false),"instructions",p.getString("aiInstructions",""),"mask",p.getBoolean("aiMask",false),"limit",p.getInt("aiMaxReplies",3),"areas",filters().optBoolean("areas",true),"connection",Models.connection(),
          "now",System.currentTimeMillis(),"jitter",ThreadLocalRandom.current().nextInt(10001));
      JSONObject result=new JSONObject("{\"data\":"+dispatch(packet.toString())+"}");
      Object data=result.get("data");
      if(data instanceof JSONObject&&((JSONObject)data).has("error"))throw new Exception(((JSONObject)data).getString("error"));
      return data;
    }
    private String platform(String input){
      try{return j("value",effect(new JSONArray(input))).toString();}
      catch(Exception e){return j("error",e.getClass().getSimpleName()).toString();}
    }
    Object effect(JSONArray r)throws Exception{
      switch(r.getString(0)){
        case "exec":case "query":{
          JSONArray params=r.getJSONArray(2);String[] args=new String[params.length()];
          for(int i=0;i<args.length;i++)args[i]=params.getString(i);
          if("query".equals(r.getString(0)))return query(r.getString(1),args);
          db.execSQL(r.getString(1),args);break;
        }
        case "contact":return Lists.contact(c,r.getString(1));
        case "publish":{
          JSONArray m=r.getJSONArray(1);
          try{Delivery.incoming(c,m.getString(0),m.getString(1),m.getLong(3),m.getInt(5));}
          catch(Exception e){error(c,e);return false;}
          break;
        }
        case "alert":{
          JSONArray m=r.getJSONArray(2);
          try{alert(c,r.getLong(1),m.getString(0),m.getString(1),m.getInt(2));}catch(Exception e){error(c,e);}
          break;
        }
        case "schedule":schedule(c);break;
        case "aiNote":status(c,r.getString(1),r.getString(2));break;
        case "send":Delivery.sendNow(c,r.getString(1),r.getString(2));break;
        case "notify":{
          int id=r.getInt(1);String key=r.getString(2);
          NotificationManager nm=c.getSystemService(NotificationManager.class);
          nm.createNotificationChannel(new NotificationChannel("drafts","Suggested replies",3));
          PendingIntent open=PendingIntent.getActivity(c,id,new Intent(c,Notice.class).putExtra("draft",key),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
          nm.notify("draft",id,new Notification.Builder(c,"drafts").setSmallIcon(android.R.drawable.ic_dialog_email).setContentTitle("Draft ready").setContentText("Open to review and edit").setContentIntent(open).setAutoCancel(true).build());
          break;
        }
        default:throw new Exception("Unexpected Android operation");
      }
      return true;
    }
  }
  static synchronized Object change(Context c,JSONArray action)throws Exception{
    return new Host(c).run(action);
  }
  static synchronized void finishMessage(Context c,long id)throws Exception{
    change(c,a("finish",id));
    refresh(c);
  }
  static synchronized void schedule(Context c){
    try{
      for(int id:new int[]{DELIVERY,REPLY}){
        JSONArray q=query(id==DELIVERY?"SELECT deadline FROM delivery ORDER BY deadline LIMIT 1":"SELECT due FROM replies ORDER BY due LIMIT 1");
        if(q.length()==0)continue;
        long delay=Math.max(0,q.getJSONArray(0).getLong(0)-System.currentTimeMillis());
        JobInfo info=new JobInfo.Builder(id,new ComponentName(c,DispatchJob.class)).setPersisted(true)
          .setMinimumLatency(delay).setOverrideDeadline(delay+1500).build();
        if(c.getSystemService(JobScheduler.class).schedule(info)!=JobScheduler.RESULT_SUCCESS)throw new Exception("Delivery scheduler unavailable");
      }
    }catch(Exception e){error(c,e);}
  }

  static String model(Context c,JSONArray input)throws Exception{
    String route=input.getString(0),prompt=input.getString(1);
    if(route.isEmpty())return Models.local(c,prompt,400);
    String provider=get("preferred");
    return Models.request(provider,get("model"+provider),on("responses"),prompt,false,route,true);
  }
  // Per-conversation AI status the thread screen shows: generating, scheduled, sent or failed with a reason.
  static void status(Context c,String phone,String text){
    p.edit().putString("ai:"+phone,java.text.DateFormat.getTimeInstance(3).format(new java.util.Date())+" · "+text).apply();
    refresh(c);
  }
  private static void reply(Context c,JSONArray job)throws Exception{
    String phone=job.getString(0);
    try{
      Object prompt=change(c,a("step",job));
      if(prompt instanceof JSONArray){
        status(c,phone,"Generating reply…");
        String answer=model(c,(JSONArray)prompt);
        change(c,a("step",job,answer));
        JSONArray left=query("SELECT response FROM replies WHERE phone=? AND response<>''",phone);
        status(c,phone,left.length()>0?"Reply ready, sending shortly":"Reply done");
      }else if(!job.getString(3).isEmpty())status(c,phone,"Reply sent");
    }catch(Exception e){
      String why=e.getMessage();
      status(c,phone,"Failed: "+(why==null||why.isEmpty()?e.getClass().getSimpleName():why));
      throw e;
    }
    refresh(c);
  }
  public boolean onStartJob(JobParameters job){
    init(this);boolean delivery=job.getJobId()==DELIVERY;
    (delivery?io:sms).execute(()->{
      try{
        String now=String.valueOf(System.currentTimeMillis());
        JSONArray list=query(delivery?"SELECT id FROM delivery WHERE deadline<=?":"SELECT phone,id,generation,response FROM replies WHERE due<=? ORDER BY due LIMIT 1",now);
        for(int i=0;i<list.length();i++){
          JSONArray j=list.getJSONArray(i);
          if(delivery){finishMessage(this,j.getLong(0));continue;}
          try{reply(this,j);}finally{db.execSQL("DELETE FROM replies WHERE id=? AND generation=? AND response=?",new Object[]{j.getLong(1),j.getLong(2),j.getString(3)});}
        }
      }catch(Exception e){error(this,e);}
      finally{new Handler(Looper.getMainLooper()).post(()->{jobFinished(job,false);schedule(this);});}
    });return true;
  }
  public boolean onStopJob(JobParameters p){return true;}
}
