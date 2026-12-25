using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rectangle = Microsoft.UI.Xaml.Shapes.Rectangle;
using WinUIEditor;

namespace MyTextEditor;
internal sealed partial class MainWindow
{
    private void ShowFind(){searchPanel.Visibility=Visibility.Visible;if(Active is{} d&&!string.IsNullOrEmpty(d.Surface.SelectedText))findBox.Text=d.Surface.SelectedText;findBox.Focus(FocusState.Programmatic);findBox.SelectAll();QueueHighlights();}
    private void QueueHighlights(){highlightTimer.Stop();highlightTimer.Start();}
    private void UpdateHighlights()
    {
        if(Active is not{} doc)return;updatingHighlights=true;
        try{
            bool fromPanel=searchPanel.Visibility==Visibility.Visible;string word=fromPanel?findBox.Text:doc.Surface.SelectedText;
            doc.Matches=word.Length is >0 and <256?doc.Surface.Matches(word,fromPanel?matchCase.IsChecked==true:true,fromPanel?wholeWord.IsChecked==true:true):new();
            doc.Surface.HighlightMatches(doc.Matches);DrawMatchMap(doc);matchCount.Text=doc.Matches.Count==10000?"10,000+":$"{doc.Matches.Count:N0} matches";
            HighlightBracket(doc);if(doc.PreviewVisible)doc.Preview.Content=MarkdownPreview.Render(doc.Surface.Text);
        }catch(Exception ex){Diagnostics.Write($"Highlight failed: {ex}");}finally{updatingHighlights=false;}
    }
    private void DrawMatchMap(Document doc)
    {
        doc.MatchMap.Children.Clear();double h=doc.MatchMap.ActualHeight;if(h<=0)return;long lines=Math.Max(1,doc.Surface.Engine.LineCount);
        foreach(var match in doc.Matches.Take(1500)){
            var r=new Rectangle{Width=6,Height=3,Fill=new SolidColorBrush(ColorHelper.FromArgb(230,224,161,45))};
            Canvas.SetTop(r,Math.Clamp(doc.Surface.Engine.LineFromPosition(match.Start)/(double)lines*h,0,Math.Max(0,h-3)));doc.MatchMap.Children.Add(r);}
    }
    private void FindNext(bool previous)
    {
        if(Active is not{} d)return;var list=d.Surface.Matches(findBox.Text,matchCase.IsChecked==true,wholeWord.IsChecked==true);if(list.Count==0)return;var e=d.Surface.Engine;
        var match=previous?list.LastOrDefault(m=>m.Start<e.SelectionStart,list[^1]):list.FirstOrDefault(m=>m.Start>=e.SelectionEnd,list[0]);e.SetSel(match.Start,match.End);e.ScrollCaret();d.Surface.FocusEditor();QueueHighlights();
    }
    private void ReplaceOne()
    {
        if(Active is not{} d||string.IsNullOrEmpty(findBox.Text))return;if(string.Equals(d.Surface.SelectedText,findBox.Text,matchCase.IsChecked==true?StringComparison.Ordinal:StringComparison.OrdinalIgnoreCase))d.Surface.Engine.ReplaceSel(replaceBox.Text);FindNext(false);
    }
    private void ReplaceAll()
    {
        if(Active is not{} d||string.IsNullOrEmpty(findBox.Text))return;var list=d.Surface.Matches(findBox.Text,matchCase.IsChecked==true,wholeWord.IsChecked==true,int.MaxValue);var e=d.Surface.Engine;
        e.BeginUndoAction();try{foreach(var m in list.AsEnumerable().Reverse()){e.SetTargetRange(m.Start,m.End);e.ReplaceTarget(EditorSurface.ByteLength(replaceBox.Text),replaceBox.Text);}}finally{e.EndUndoAction();}QueueHighlights();
    }
    private void SelectMatches()
    {
        if(Active is not{} d)return;
        var e=d.Surface.Engine;
        string value=d.Surface.SelectedText;
        if(value.Length==0)
        {
            long pos=e.CurrentPos;
            long start=e.WordStartPosition(pos,true),end=e.WordEndPosition(pos,true);
            if(start==end)return;
            e.SetSel(start,end);
            value=d.Surface.SelectedText;
        }
        var list=d.Surface.Matches(value,true,true);if(list.Count==0)return;
        long original=e.SelectionStart;
        var primary=list.FirstOrDefault(m=>m.Start==original,list[0]);
        e.ClearSelections();e.SetSelection(primary.End,primary.Start);
        foreach(var m in list)if(m!=primary)e.AddSelection(m.End,m.Start);
        d.Surface.FocusEditor();QueueHighlights();
    }
    private void AddNextMatch()
    {
        if(Active is not{} d)return;var e=d.Surface.Engine;if(e.SelectionStart==e.SelectionEnd){long pos=e.CurrentPos;e.SetSel(e.WordStartPosition(pos,true),e.WordEndPosition(pos,true));return;}
        string value=d.Surface.SelectedText;var list=d.Surface.Matches(value,true,true);if(list.Count==0)return;var next=list.FirstOrDefault(m=>m.Start>=e.SelectionEnd,list[0]);e.AddSelection(next.End,next.Start);e.ScrollCaret();d.Surface.FocusEditor();
    }
    private void Indent(int amount)
    {
        if(E is not{} e)return;long first=e.LineFromPosition(e.SelectionStart),last=e.LineFromPosition(e.SelectionEnd);if(last>first&&e.SelectionEnd==e.PositionFromLine(last))last--;e.BeginUndoAction();try{for(long n=first;n<=last;n++)e.SetLineIndentation(n,Math.Max(0,e.GetLineIndentation(n)+amount));}finally{e.EndUndoAction();}
    }
    private void ToggleComment()
    {
        if(Active is not{} d)return;string token=d.Language switch{"powershell" or "python" or "yaml"=>"#","plaintext" or "markdown" or "xml" or "html"=>"",_=>"//"};if(token=="")return;var e=d.Surface.Engine;
        long first=e.LineFromPosition(e.SelectionStart),last=e.LineFromPosition(e.SelectionEnd);if(last>first&&e.SelectionEnd==e.PositionFromLine(last))last--;
        bool remove=true;for(long n=first;n<=last;n++)if(!e.GetLine(n).TrimStart().StartsWith(token,StringComparison.Ordinal))remove=false;
        e.BeginUndoAction();try{for(long n=last;n>=first;n--){long pos=e.GetLineIndentPosition(n);if(remove){var line=e.GetLine(n).TrimStart();int bytes=token.Length+(line.Length>token.Length&&line[token.Length]==' '?1:0);e.SetTargetRange(pos,pos+bytes);e.ReplaceTarget(0,"");}else e.InsertText(pos,token+" ");}}finally{e.EndUndoAction();}
    }
    private static long BracketPosition(Editor e)
    {
        long pos=e.CurrentPos;if(pos<e.Length&&"()[]{}".Contains((char)e.GetCharAt(pos)))return pos;if(pos>0&&"()[]{}".Contains((char)e.GetCharAt(pos-1)))return pos-1;return -1;
    }
    private void HighlightBracket(Document d){var e=d.Surface.Engine;long pos=BracketPosition(e);if(pos<0){e.BraceHighlight(-1,-1);return;}long match=e.BraceMatch(pos,0);e.BraceHighlight(match>=0?pos:-1,match);}
    private void GoToBracket(){if(E is not{} e)return;long pos=BracketPosition(e);if(pos<0)return;long match=e.BraceMatch(pos,0);if(match>=0){e.GotoPos(match);e.ScrollCaret();}}
    private static string DetectLanguage(string? path)=>Path.GetExtension(path)?.ToLowerInvariant() switch
    {
        ".cs"=>"csharp",".c" or ".cpp" or ".h" or ".hpp"=>"cpp",".js" or ".ts" or ".jsx" or ".tsx"=>"javascript",".json"=>"json",".html" or ".htm"=>"html",".xml" or ".xaml" or ".csproj"=>"xml",".yml" or ".yaml"=>"yaml",".ps1" or ".psm1" or ".psd1"=>"powershell",".php"=>"php",".py"=>"python",".md" or ".markdown"=>"markdown",".swift"=>"swift",_=>"plaintext"
    };
    private static string BuiltInLanguage(string lang)=>lang is "cpp" or "csharp" or "javascript" or "json" or "html" or "xml" or "yaml"?lang:"plaintext";
    private void SetLanguage(Document doc,string language){doc.Language=language;doc.Surface.SetLanguage(BuiltInLanguage(language));ScheduleColor(doc,0);RefreshStatus();}
    private void ScheduleColor(Document doc,int delay)
    {
        doc.Coloring?.Cancel();
        if(doc.Language is not ("python" or "powershell" or "php" or "swift" or "markdown"))return;
        var source=new CancellationTokenSource();
        doc.Coloring=source;
        doc.ColorTask=ColorAsync(doc,source,delay);
    }

    private async Task ColorAsync(Document doc,CancellationTokenSource source,int delay)
    {
        var token=source.Token;
        try
        {
            if(delay>0)await Task.Delay(delay,token);
            var editor=doc.Surface.Engine;
            if(editor.Length>8*1024*1024 || editor.Length==0)return;
            string text=doc.Surface.Text, language=doc.Language;
            var styles=await Task.Run(()=>SupplementalSyntax.Compute(text,language,token),token);
            if(!token.IsCancellationRequested && docs.ContainsKey(doc.Tab))
                SupplementalSyntax.Apply(styles,editor,doc.Surface.ActualTheme==ElementTheme.Dark);
        }
        catch(OperationCanceledException) when(token.IsCancellationRequested){}
        catch(Exception ex){Diagnostics.Write($"Coloring failed: {ex}");}
        finally{if(doc.Coloring==source)doc.Coloring=null;source.Dispose();}
    }

    private void TogglePreview(){if(Active is not{} d)return;d.PreviewVisible=!d.PreviewVisible;d.Preview.Visibility=d.PreviewVisible?Visibility.Visible:Visibility.Collapsed;d.PreviewColumn.Width=d.PreviewVisible?new GridLength(1,GridUnitType.Star):new GridLength(0);if(d.PreviewVisible)d.Preview.Content=MarkdownPreview.Render(d.Surface.Text);}
}




