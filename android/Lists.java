package local.filter;
import static local.filter.Core.*;
import android.app.job.*;
import android.content.*;
import android.database.*;
import android.database.sqlite.*;
import android.net.Uri;
import android.provider.ContactsContract.PhoneLookup;
import java.io.*;
import java.net.*;
import java.util.zip.GZIPInputStream;
import org.json.*;

public final class Lists extends JobService {
  static boolean contact(Context c,String key){
    if(c.checkSelfPermission("android.permission.READ_CONTACTS")!=0)return false;
    try(Cursor cur=c.getContentResolver().query(Uri.withAppendedPath(PhoneLookup.CONTENT_FILTER_URI,Uri.encode(key)),new String[]{"_id"},null,null,null)){
      return cur!=null&&cur.moveToFirst();
    }catch(Exception ignored){return false;}
  }
  static JSONObject policy(Context c,String from,boolean failed,boolean known)throws Exception{
    return (JSONObject)new DispatchJob.Host(c).run(a("policy",from,failed,known));
  }
  static void schedule(Context c)throws Exception{
    JobScheduler scheduler=c.getSystemService(JobScheduler.class);
    if(query("SELECT 1 FROM feeds LIMIT 1").length()==0){scheduler.cancel(3103);return;}
    if(scheduler.getPendingJob(3103)==null && scheduler.schedule(new JobInfo.Builder(3103,new ComponentName(c,Lists.class))
      .setPersisted(true).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPeriodic(86400000L).build())!=JobScheduler.RESULT_SUCCESS)throw new IOException("Automatic updates unavailable. Use Refresh.");
  }
  static void stage(SQLiteStatement st,StringBuilder rows)throws Exception{
    JSONArray keys=(JSONArray)invoke("feed","data",rows.toString());rows.setLength(0);
    for(int i=0;i<keys.length();i++){st.bindString(1,keys.getString(i));st.executeInsert();}
  }
  static synchronized int load(Context c,String url)throws Exception{
    URL source=new URL(url);
    if(!"https".equals(source.getProtocol())||source.getUserInfo()!=null)throw new IOException("Use a public HTTPS URL");
    db.execSQL("INSERT OR IGNORE INTO feeds(url) VALUES(?)",new Object[]{url});
    schedule(c);
    HttpURLConnection h=(HttpURLConnection)source.openConnection();
    h.setConnectTimeout(15000);h.setReadTimeout(30000);h.setInstanceFollowRedirects(false);
    h.setRequestProperty("Accept-Encoding","identity");
    try{
      if(h.getResponseCode()!=200)throw new IOException("Feed HTTP "+h.getResponseCode());
      db.execSQL("CREATE TABLE IF NOT EXISTS feed_stage(phone TEXT PRIMARY KEY) WITHOUT ROWID");
      db.execSQL("DELETE FROM feed_stage");
      try(BufferedInputStream data=new BufferedInputStream(h.getInputStream());
          SQLiteStatement st=db.compileStatement("INSERT OR IGNORE INTO feed_stage VALUES(?)")){
        data.mark(2);boolean gz=data.read()==31&&data.read()==139;data.reset();
        BufferedReader in=new BufferedReader(new InputStreamReader(gz?new GZIPInputStream(data):data,"UTF-8"));
        StringBuilder batch=new StringBuilder();String line;long size=0;
        while((line=in.readLine())!=null){
          size+=line.length()+1;if(size>96000000)throw new IOException("List too large");
          batch.append(line).append('\n');
          if(batch.length()>131072){
            db.beginTransactionNonExclusive();try{stage(st,batch);db.setTransactionSuccessful();}finally{db.endTransaction();}
          }
        }
        if(batch.length()>0){db.beginTransactionNonExclusive();try{stage(st,batch);db.setTransactionSuccessful();}finally{db.endTransaction();}}
      }
      int n=query("SELECT count(*) FROM feed_stage").getJSONArray(0).getInt(0);
      if(n==0)throw new IOException("No phone numbers found. Previous list retained.");
      db.beginTransactionNonExclusive();
      try{
        db.execSQL("DELETE FROM reputation WHERE url=?",new Object[]{url});
        db.execSQL("INSERT INTO reputation SELECT phone,? FROM feed_stage",new Object[]{url});
        db.execSQL("UPDATE feeds SET n=?,updated=?,status='Current' WHERE url=?",new Object[]{n,System.currentTimeMillis(),url});
        db.execSQL("DELETE FROM feed_stage");db.setTransactionSuccessful();
      }finally{db.endTransaction();}
      return n;
    }catch(Exception e){
      db.execSQL("UPDATE feeds SET status='Refresh failed' WHERE url=?",new Object[]{url});throw e;
    }finally{h.disconnect();}
  }
  static synchronized void remove(Context c,String url)throws Exception{
    db.beginTransaction();
    try{db.execSQL("DELETE FROM reputation WHERE url=?",new Object[]{url});db.execSQL("DELETE FROM feeds WHERE url=?",new Object[]{url});db.setTransactionSuccessful();}finally{db.endTransaction();}
    schedule(c);
  }
  public boolean onStartJob(JobParameters job){
    init(this);models.execute(()->{
      boolean retry=false;
      try{JSONArray urls=query("SELECT url FROM feeds");for(int i=0;i<urls.length();i++)try{load(this,urls.getJSONArray(i).getString(0));}catch(Exception e){retry=true;}}
      catch(Exception e){retry=true;}finally{jobFinished(job,retry);}
    });return true;
  }
  public boolean onStopJob(JobParameters j){return true;}
  static String lookup(String name,String number,String to,String key)throws Exception{
    JSONObject request=(JSONObject)invoke("reputation_request","number",number,"to",to,"provider",name);
    String id="lookup"+name;
    if(key.isEmpty())key=Models.token(id);else Models.save(id,key);
    String url=request.getString("url").replace("{key}",Uri.encode(key));
    String post=request.has("post")?request.getJSONObject("post").put("apiKey",key).toString():null;
    HttpURLConnection h=(HttpURLConnection)new URL(url).openConnection();
    try{
      h.setInstanceFollowRedirects(false);h.setConnectTimeout(12000);h.setReadTimeout(22000);
      h.setRequestProperty("Accept","application/json");
      if(request.has("header"))h.setRequestProperty(request.getString("header"),key);
      if(post!=null){h.setDoOutput(true);h.setRequestProperty("Content-Type","application/json");try(OutputStream out=h.getOutputStream()){out.write(post.getBytes("UTF-8"));}}
      if(h.getResponseCode()/100!=2)throw new IOException();
      try(BufferedReader rdr=new BufferedReader(new InputStreamReader(h.getInputStream(),"UTF-8"))){
        StringBuilder data=new StringBuilder();String line;while((line=rdr.readLine())!=null&&data.length()<64000)data.append(line);
        return new JSONObject(data.toString()).toString(2).replace(key,"[private]");
      }
    }catch(Exception ex){throw new IOException(name+" lookup failed. Check credentials, plan and connectivity.");}
    finally{h.disconnect();}
  }
}
