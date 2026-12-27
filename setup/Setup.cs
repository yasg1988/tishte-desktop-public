using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
using Microsoft.Win32;
using System.Management;
using System.Threading.Tasks;
using System.Reflection;
using System.Collections.Generic;

[assembly: AssemblyTitle("Тиште Desktop — установка")]
[assembly: AssemblyProduct("Тиште Desktop")]
[assembly: AssemblyVersion("0.7.0.0")]
[assembly: AssemblyFileVersion("0.7.0.0")]
[assembly: AssemblyInformationalVersion("0.7.0")]

class Setup:Glass {
    const string Run=@"Software\Microsoft\Windows\CurrentVersion\Run";
    const string AppId="TishteDesktop";
    static string root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Programs",AppId);
    static string exe=Path.Combine(root,"Tishte.exe");
    static string startup {get{return "\""+exe+"\" --startup";}}
    static string VersionLabel {get{return Assembly.GetExecutingAssembly().GetName().Version.ToString(3);}}
    static int Build(){
        using(var k=Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion"))
          return int.Parse(k.GetValue("CurrentBuildNumber").ToString());
    }
    static bool LowSpec(){
        try {
            using(var query=new ManagementObjectSearcher("SELECT TotalPhysicalMemory FROM Win32_ComputerSystem"))
            using(var results=query.Get())foreach(var m in results)if(Convert.ToUInt64(m["TotalPhysicalMemory"])<4500000000UL)return true;
            using(var query=new ManagementObjectSearcher("SELECT Name FROM Win32_VideoController"))
            using(var results=query.Get())foreach(var m in results)if(Convert.ToString(m["Name"]).IndexOf("Basic Display",StringComparison.OrdinalIgnoreCase)>=0)return true;
        }catch(ManagementException){}catch(UnauthorizedAccessException){}
        return false;
    }
    static int Recommend(int build,bool x64,bool low){
        if(build<7601)return -1;
        if(build<10240)return 2;
        return build>=19045&&x64&&!low?0:1;
    }
    readonly int build=Build();
    readonly bool x64=Environment.Is64BitOperatingSystem;
    int mode,recommended,hover=-1;
    bool autorun,busy,done;
    string message="";
    string[] modes={"Desktop","Lite","Legacy"};
    string[] details={"Стекло и живые миниатюры","Экономный режим для x86 и x64","Классический режим для Windows 7 / 8"};
    Rectangle[] boxes={new Rectangle(530,157,344,60),new Rectangle(530,226,344,60),new Rectangle(530,295,344,60),new Rectangle(530,365,344,40),new Rectangle(530,426,344,56),new Rectangle(858,57,32,32)};
    bool Allowed(int m){return m>=3||m==2||(m==1&&build>=10240)||(m==0&&build>=19045&&x64);}
    Setup(){
        Text="Установка · Тиште";ClientSize=new Size(948,560);
        using(var path=Round(ClientRectangle,28)) Region=new Region(path);
        BackgroundPhoto("cover");
        mode=recommended=Recommend(build,x64,LowSpec());
        using(var key=Registry.CurrentUser.OpenSubKey(Run))autorun=key!=null&&String.Equals(key.GetValue(AppId) as string,startup,StringComparison.OrdinalIgnoreCase);
        if(mode<0) message="Требуется Windows 7 SP1 или новее";
    }
    protected override void Render(Graphics g){
        g.DrawImage(scene,ClientRectangle);
        using(var shade=new System.Drawing.Drawing2D.LinearGradientBrush(ClientRectangle,Color.FromArgb(30,14,15,38),Color.FromArgb(158,8,14,30),90f))g.FillRectangle(shade,ClientRectangle);
        g.DrawImage(mark,44,42,53,53);
        LabelAt(g,"Тиште",109,43,38,White,true);
        LabelAt(g,"5 0   Ф О Н О В     /     Desktop "+VersionLabel,50,362,14,Mint);
        LabelAt(g,"Марий Эл",46,391,52,White,true);
        LabelAt(g,"на вашем столе",46,446,49,White,true);
        PanelGlass(g,new Rectangle(498,36,408,488),32,ClientRectangle);
        LabelAt(g,done?"Готово":"Установка",530,68,34,White,true);
        LabelAt(g,"×",865,60,22,White);
        LabelAt(g,"Windows "+(build>=22000?"11":build>=10240?"10":build>=9600?"8.1":build>=9200?"8":"7")+"   /   "+(x64?"64":"32")+" бита",532,115,16,Pale);
        for(int i=0;i<3;i++){
            var r=boxes[i];bool selected=mode==i;
            Tile(g,r,15,Color.FromArgb(selected?65:hover==i?42:16,selected?Mint:White),selected?190:48);
            LabelAt(g,modes[i],r.X+16,r.Y+6,18,Allowed(i)?White:Color.LightGray);
            LabelAt(g,Allowed(i)?details[i]:"Недоступно на этом ПК",r.X+16,r.Y+32,13,Pale);
            if(i==recommended)LabelAt(g,"Рекомендуем",r.X+193,r.Y+9,13,Mint);
            g.DrawEllipse(Pens.White,r.Right-33,r.Y+21,16,16);
            if(selected)using(var b=new SolidBrush(Mint))g.FillEllipse(b,r.Right-30,r.Y+24,10,10);
        }
        Tile(g,new Rectangle(532,374,42,22),11,autorun?Mint:Color.FromArgb(68,White),90);
        g.FillEllipse(autorun?Brushes.MidnightBlue:Brushes.White,autorun?555:535,377,16,16);
        LabelAt(g,"Запускать при входе в Windows",589,374,15,White);
        Tile(g,boxes[4],20,hover==4?White:Mint,150);
        LabelAt(g,busy?"Устанавливаем…":done?"Открыть Тиште":"Установить",644,441,19,Color.FromArgb(14,40,47));
        if(message!="")LabelAt(g,message,532,491,13,White);
    }
    static void Extract(string key,string path){
        using(var s=Asset(key))using(var f=new FileStream(path,FileMode.CreateNew,FileAccess.Write))s.CopyTo(f);
    }
    // Stage the new shortcut beside the old one. A foreign shortcut stays untouched.
    static bool StageShortcut(int mode,string file,string staged){
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        if(File.Exists(file)){
            dynamic existing=shell.CreateShortcut(file);
            if(!String.Equals((string)existing.TargetPath,exe,StringComparison.OrdinalIgnoreCase))return false;
        }
        dynamic link=shell.CreateShortcut(staged);
        link.TargetPath=exe;link.WorkingDirectory=root;link.Arguments=mode==0?"--integrated":"";
        link.Save();
        return true;
    }
    static void Publish(string staged,string path,string backup,Stack<Action> undo){
        if(File.Exists(path)){
            File.Replace(staged,path,backup);
            undo.Push(()=>File.Replace(backup,path,null));
        }else{
            File.Move(staged,path);
            undo.Push(()=>File.Delete(path));
        }
    }
    static void Cleanup(string path){
        try{File.Delete(path);}catch(IOException){}catch(UnauthorizedAccessException){}
    }
    static void InstallFiles(int mode,string programs,Action finish){
        if(String.IsNullOrEmpty(programs))throw new DirectoryNotFoundException();
        Directory.CreateDirectory(root);
        Directory.CreateDirectory(programs);
        string id="."+Guid.NewGuid().ToString("N");
        string credits=Path.Combine(root,"CREDITS.txt");
        string shortcut=Path.Combine(programs,"Тиште Desktop.lnk");
        string binary=exe+id+".tmp",notes=credits+id+".tmp",link=shortcut+id+".lnk";
        string notesBackup=credits+id+".bak",linkBackup=shortcut+id+".bak";
        var undo=new Stack<Action>();
        try{
            Extract(mode==0?"Desktop":mode==1?"Lite":"Legacy",binary);
            Extract("credits",notes);
            Publish(binary,exe,exe+id+".bak",undo);
            Publish(notes,credits,notesBackup,undo);
            if(StageShortcut(mode,shortcut,link))Publish(link,shortcut,linkBackup,undo);
            finish();
            // Retain the previous executable for manual recovery.
            Cleanup(notesBackup);Cleanup(linkBackup);
        }catch(Exception error){
            var failures=new List<Exception>{error};
            while(undo.Count>0){
                try{undo.Pop()();}catch(Exception failure){failures.Add(failure);}
            }
            if(failures.Count>1)throw new AggregateException(failures);
            throw;
        }finally{
            Cleanup(binary);Cleanup(notes);Cleanup(link);
        }
    }
    static bool StartupChange(object before,bool auto){
        bool owned=String.Equals(before as string,startup,StringComparison.OrdinalIgnoreCase);
        if(auto&&((before!=null&&!owned)||startup.Length>=260))throw new InvalidOperationException();
        return auto?!String.Equals(before as string,startup,StringComparison.Ordinal):owned;
    }
    static void Install(int mode,bool auto){
        bool first;
        using(var gate=new System.Threading.Mutex(true,@"Local\TishteDesktop.Setup",out first)){
            if(!first)throw new IOException();
            try{
                using(var k=Registry.CurrentUser.CreateSubKey(Run)){
                    object before=k.GetValue(AppId,null,RegistryValueOptions.DoNotExpandEnvironmentNames);
                    bool change=StartupChange(before,auto);
                    InstallFiles(mode,Environment.GetFolderPath(Environment.SpecialFolder.Programs),()=>{
                        if(!change)return;
                        if(!Object.Equals(before,k.GetValue(AppId,null,RegistryValueOptions.DoNotExpandEnvironmentNames)))
                            throw new InvalidOperationException();
                        // Last operation. A failed write rolls back all staged files.
                        if(auto)k.SetValue(AppId,startup,RegistryValueKind.String);
                        else k.DeleteValue(AppId,false);
                    });
                }
            }finally{gate.ReleaseMutex();}
        }
    }
    async void Choose(int i){
        if(busy)return;
        if(i==5){Close();return;}
        if(done&&i==4){
            try{Process.Start(exe,mode==0?"--integrated":"");Close();}catch{message="Не удалось открыть Тиште";Invalidate();}
            return;
        }
        if(done||mode<0||i<0||!Allowed(i))return;
        if(i<3)mode=i;
        if(i==3)autorun=!autorun;
        if(i==4){
            busy=true;message="";Refresh();
            try{await Task.Run(()=>Install(mode,autorun));done=true;}
            catch(AggregateException){message="Откат не завершён. Проверьте файлы .bak";}
            catch(IOException){message="Закройте Тиште и проверьте место на диске";}
            catch(Exception){message="Проверьте права на папку и автозагрузку";}
            busy=false;
        }
        Invalidate();
    }
    int Hit(Point p){return Array.FindIndex(boxes,r=>r.Contains(p));}
    protected override void OnMouseMove(MouseEventArgs e){int i=Hit(e.Location);if(i!=hover){hover=i;Cursor=i>=0&&Allowed(i)?Cursors.Hand:Cursors.Default;Invalidate();}}
    protected override void OnMouseClick(MouseEventArgs e){if(e.Button==MouseButtons.Left)Choose(Hit(e.Location));}
    protected override void OnKeyDown(KeyEventArgs e){
        if(e.KeyCode==Keys.Escape)Choose(5);
        if(e.KeyCode==Keys.Space)Choose(3);
        if(e.KeyCode==Keys.Enter)Choose(4);
        if(e.KeyCode==Keys.Down)Choose(Math.Min(mode+1,2));
        if(e.KeyCode==Keys.Up)Choose(Math.Max(mode-1,0));
    }
    protected override void OnFormClosing(FormClosingEventArgs e){if(busy)e.Cancel=true;base.OnFormClosing(e);}
    static string Digest(Stream s){
        using(s)using(var hash=System.Security.Cryptography.SHA256.Create())
            return Convert.ToBase64String(hash.ComputeHash(s));
    }
    // Both modes operate on copies under a unique temporary directory only.
    // No user registry, real shortcuts, shell process or actual preferences are changed.
    static int Check(string previous){
        string sandbox=Path.Combine(Path.GetTempPath(),"TishteCheck-"+Guid.NewGuid().ToString("N"));
        root=Path.Combine(sandbox,"Programs",AppId);exe=Path.Combine(root,"Tishte.exe");
        string programs=Path.Combine(sandbox,"Start Menu","Programs");
        string shortcut=Path.Combine(programs,"Тиште Desktop.lnk");
        string credits=Path.Combine(root,"CREDITS.txt");
        string settings=Path.Combine(sandbox,AppId,"language.txt");
        try{
            if(!StartupChange(null,true)||StartupChange(null,false)||!StartupChange(startup,false)
                ||StartupChange(startup,true)||StartupChange("foreign",false))return 4;
            try{StartupChange("foreign",true);return 5;}catch(InvalidOperationException){}
            Directory.CreateDirectory(root);
            Directory.CreateDirectory(programs);
            Directory.CreateDirectory(Path.GetDirectoryName(settings));
            File.WriteAllText(settings,"mhr");
            if(previous==null){
                // Simulate failure on a clean PC after publishing the shortcut.
                try{InstallFiles(0,programs,()=>{throw new InvalidOperationException("clean rollback");});return 14;}
                catch(InvalidOperationException injected){if(injected.Message!="clean rollback")throw;}
                if(File.Exists(exe)||File.Exists(credits)||File.Exists(shortcut))return 15;
                File.WriteAllText(exe,"old");
            }
            else File.Copy(previous,exe);
            File.WriteAllText(credits,"old credits");
            StageShortcut(1,shortcut,shortcut);
            string old=Digest(File.OpenRead(exe)),oldLink=Digest(File.OpenRead(shortcut));
            try{InstallFiles(0,programs,()=>{throw new InvalidOperationException("test rollback");});return 6;}
            catch(InvalidOperationException injected){if(injected.Message!="test rollback")throw;}
            if(Digest(File.OpenRead(exe))!=old||File.ReadAllText(credits)!="old credits"
                ||Digest(File.OpenRead(shortcut))!=oldLink)return 7;
            foreach(int i in previous==null?new[]{0,1,2}:new[]{0}){
                InstallFiles(i,programs,()=>{});
                if(Digest(File.OpenRead(exe))!=Digest(Asset(i==0?"Desktop":i==1?"Lite":"Legacy")))return 8;
                if(Digest(File.OpenRead(credits))!=Digest(Asset("credits")))return 9;
                dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
                dynamic link=shell.CreateShortcut(shortcut);
                if(!String.Equals((string)link.TargetPath,exe,StringComparison.OrdinalIgnoreCase)
                    ||(string)link.Arguments!=(i==0?"--integrated":""))return 10;
                if(i==0){
                    string[] backups=Directory.GetFiles(root,"Tishte.exe.*.bak");
                    if(backups.Length!=1||Digest(File.OpenRead(backups[0]))!=old)return 11;
                }
            }
            if(File.ReadAllText(settings)!="mhr"||Directory.GetFiles(root,"*.tmp").Length!=0
                ||Directory.GetFiles(programs).Length!=1)return 12;
            return 0;
        }finally{if(Directory.Exists(sandbox))Directory.Delete(sandbox,true);}
    }
    [STAThread] static int Main(string[] args){
        Application.EnableVisualStyles();
        if((args.Length==1&&args[0]=="--check")||(args.Length==2&&args[0]=="--check-upgrade")){
            if(Recommend(7601,false,true)!=2||Recommend(9600,true,false)!=2||Recommend(19045,false,false)!=1||Recommend(22621,true,false)!=0||Recommend(19045,true,true)!=1)return 1;
            foreach(string k in new[]{"Legacy","Lite","Desktop"})using(var s=Asset(k))if(s==null||s.ReadByte()!=77||s.ReadByte()!=90)return 2;
            try{return Check(args.Length==2?args[1]:null);}catch(Exception){return 13;}
        }
        using(var setup=new Setup()){
            if(args.Length==1&&args[0]=="--preview")setup.Snapshot(Path.Combine(Application.StartupPath,"Setup-preview.png"));
            else Application.Run(setup);
        }
        return 0;
    }
}
