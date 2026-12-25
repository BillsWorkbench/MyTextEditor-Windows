using Microsoft.UI.Xaml.Controls;
using System.Text;
using System.Text.RegularExpressions;

namespace MyTextEditor;
internal sealed partial class MainWindow
{
    private sealed record Replacement(string Path,string Before,string After,Encoding Encoding,int Count,DateTime WriteTime,long Length);
    private async Task ReplaceInFolderAsync()
    {
        if(rootFolder is null){await OpenFolderAsync();if(rootFolder is null)return;}
        string folder=rootFolder;
        string? what=await AskAsync("Find text in folder",findBox.Text);if(string.IsNullOrEmpty(what))return;
        string? replacement=await AskAsync("Replace with (blank deletes the matching text)",replaceBox.Text);if(replacement is null)return;
        var options=RegexOptions.CultureInvariant;if(matchCase.IsChecked!=true)options|=RegexOptions.IgnoreCase;
        string pattern=Regex.Escape(what);if(wholeWord.IsChecked==true)pattern=@"(?<!\w)"+pattern+@"(?!\w)";
        var matcher=new Regex(pattern,options,TimeSpan.FromSeconds(1));
        var openPaths=docs.Values.Where(d=>d.Path is not null).Select(d=>d.Path!).ToHashSet(StringComparer.OrdinalIgnoreCase);
        status.Text="Scanning folder for replacement…";
        var candidates=await Task.Run(async()=>{
            var list=new List<Replacement>();var enumeration=new EnumerationOptions{RecurseSubdirectories=true,IgnoreInaccessible=true,AttributesToSkip=FileAttributes.Hidden|FileAttributes.System|FileAttributes.ReparsePoint};
            foreach(var file in Directory.EnumerateFiles(folder,"*",enumeration))
            {
                if(openPaths.Contains(file)||Path.GetRelativePath(folder,file).StartsWith("MyTextEditor Backup ",StringComparison.OrdinalIgnoreCase))continue;
                try{
                    var fi=new FileInfo(file);if(fi.Length>16*1024*1024)continue;
                    var data=await ReadFileAsync(file);if(data is null)continue;int count=matcher.Matches(data.Value.Text).Count;if(count==0)continue;
                    string updated=matcher.Replace(data.Value.Text,_=>replacement);if(updated==data.Value.Text)continue;
                    list.Add(new(file,data.Value.Text,updated,data.Value.Encoding,count,fi.LastWriteTimeUtc,fi.Length));if(list.Count>=500)break;
                }catch(IOException){}catch(UnauthorizedAccessException){}catch(RegexMatchTimeoutException){}
            }return list;
        });
        if(candidates.Count==0){await ErrorAsync("Replace in Folder","No matching closed text files. Open documents and unreadable files are skipped.");RefreshStatus();return;}
        string list=string.Join("\n",candidates.Take(25).Select(c=>$"{Path.GetRelativePath(folder,c.Path)}  ({c.Count})"));
        if(candidates.Count>25)list+=$"\n…and {candidates.Count-25} more.";
        string backup=Path.Combine(folder,"MyTextEditor Backup "+DateTime.Now.ToString("yyyyMMdd-HHmmss")+"-"+Guid.NewGuid().ToString("N")[..6]);
        var dlg=new ContentDialog{XamlRoot=layout.XamlRoot,Title=$"Replace {candidates.Sum(c=>c.Count):N0} matches in {candidates.Count} files?",Content=new ScrollViewer{MaxHeight=400,Content=new TextBlock{Text=$"Backups will be saved under:\n{backup}\n\nOpen documents are excluded; at most 500 matching files per operation. Files changed since the scan are skipped.\n\n{list}",TextWrapping=Microsoft.UI.Xaml.TextWrapping.Wrap}},PrimaryButtonText="Replace and Back Up",CloseButtonText="Cancel",DefaultButton=ContentDialogButton.Close};
        if(await dlg.ShowAsync()!=ContentDialogResult.Primary){RefreshStatus();return;}
        var outcome=await Task.Run(async()=>{
            int changed=0,skipped=0;
            foreach(var c in candidates)
            {
                string? temp=null;
                try{
                    var fi=new FileInfo(c.Path);
                    if(!fi.Exists||fi.Length!=c.Length||fi.LastWriteTimeUtc!=c.WriteTime){skipped++;continue;}
                    var current=await ReadFileAsync(c.Path);if(current is null||current.Value.Text!=c.Before){skipped++;continue;}
                    string saved=Path.Combine(backup,Path.GetRelativePath(folder,c.Path));Directory.CreateDirectory(Path.GetDirectoryName(saved)!);File.Copy(c.Path,saved,false);
                    temp=Path.Combine(Path.GetDirectoryName(c.Path)!,".MyTextEditor-"+Guid.NewGuid().ToString("N")+".tmp");
                    await File.WriteAllTextAsync(temp,c.After,c.Encoding);
                    fi.Refresh();if(!fi.Exists||fi.Length!=c.Length||fi.LastWriteTimeUtc!=c.WriteTime){skipped++;continue;}
                    File.Move(temp,c.Path,true);temp=null;changed++;
                }catch(Exception ex)when(ex is IOException or UnauthorizedAccessException){Diagnostics.Write($"Folder replace skipped {c.Path}: {ex.Message}");skipped++;}
                finally{if(temp is not null)try{File.Delete(temp);}catch(IOException){}catch(UnauthorizedAccessException){}}
            }return(changed,skipped);
        });
        RefreshTree();RefreshStatus();await ErrorAsync("Folder replacement complete",$"Changed {outcome.changed} files; skipped {outcome.skipped}. Backups: {backup}");
    }
}
