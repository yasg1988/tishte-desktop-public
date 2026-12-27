using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
using Microsoft.Win32;
using System.Management;
using System.Threading.Tasks;

class Setup:Glass {
    const string Run=@"Software\Microsoft\Windows\CurrentVersion\Run";
    const string AppId="TishteDesktop";
    static string root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Programs",AppId);
    static string exe=Path.Combine(root,"Tishte.exe");
    static string startup="\""+exe+"\" --startup";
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
        LabelAt(g,"5 0   Ф О Н О В     /     0.7 Preview",50,362,14,Mint);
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
    static void Shortcut(int mode){
        string dir=Environment.GetFolderPath(Environment.SpecialFolder.Programs);
        string file=Path.Combine(dir,"Тиште Desktop.lnk");
        dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link=shell.CreateShortcut(file);
        if(File.Exists(file)&&!String.Equals((string)link.TargetPath,exe,StringComparison.OrdinalIgnoreCase))return;
        link.TargetPath=exe;link.WorkingDirectory=root;link.Arguments=mode==0?"--integrated":"";
        link.Save();
    }
    static void Install(int mode,bool auto,bool test=false){
        Directory.CreateDirectory(root);
        string tmp=Path.Combine(root,Guid.NewGuid().ToString("N")+".tmp");
        string old=File.Exists(exe)?exe+"."+Guid.NewGuid().ToString("N")+".bak":null;
        using(var k=test?null:Registry.CurrentUser.CreateSubKey(Run)){
            string before=test?null:k.GetValue(AppId) as string;
            if(auto&&before!=null&&!String.Equals(before,startup,StringComparison.OrdinalIgnoreCase))throw new InvalidOperationException();
            try{
                Extract(mode==0?"Desktop":mode==1?"Lite":"Legacy",tmp);
                if(old!=null) File.Replace(tmp,exe,old);else File.Move(tmp,exe);
                try{
                    string credits=Path.Combine(root,"CREDITS.txt");
                    Extract("credits",tmp);
                    if(File.Exists(credits))File.Replace(tmp,credits,null);else File.Move(tmp,credits);
                    if(test)return;
                    Shortcut(mode);
                    if(auto)k.SetValue(AppId,startup);
                    else if(String.Equals(before,startup,StringComparison.OrdinalIgnoreCase))k.DeleteValue(AppId,false);
                }catch{
                    if(old!=null)File.Replace(old,exe,null);else File.Delete(exe);
                    throw;
                }
            }finally{if(File.Exists(tmp))File.Delete(tmp);}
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
    [STAThread] static int Main(string[] args){
        Application.EnableVisualStyles();
        if(args.Length==1&&args[0]=="--check"){
            if(Recommend(7601,false,true)!=2||Recommend(9600,true,false)!=2||Recommend(19045,false,false)!=1||Recommend(22621,true,false)!=0||Recommend(19045,true,true)!=1)return 1;
            foreach(string k in new[]{"Legacy","Lite","Desktop"})using(var s=Asset(k))if(s==null||s.ReadByte()!=77||s.ReadByte()!=90)return 2;
            root=Path.Combine(Path.GetTempPath(),"TishteCheck-"+Guid.NewGuid().ToString("N"));
            exe=Path.Combine(root,"Tishte.exe");
            try{
                foreach(int i in new[]{0,1,2}){
                    Install(i,false,true);
                    using(var src=Asset(i==0?"Desktop":i==1?"Lite":"Legacy"))
                        if(new FileInfo(exe).Length!=src.Length)return 3;
                }
            }finally{if(Directory.Exists(root))Directory.Delete(root,true);}
            return 0;
        }
        using(var setup=new Setup()){
            if(args.Length==1&&args[0]=="--preview")setup.Snapshot(Path.Combine(Application.StartupPath,"Setup-preview.png"));
            else Application.Run(setup);
        }
        return 0;
    }
}
