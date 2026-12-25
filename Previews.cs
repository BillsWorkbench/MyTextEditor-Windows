using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Documents;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Text;
using System.Text;
using System.Text.RegularExpressions;
using System.Runtime.InteropServices.WindowsRuntime;
using WinUIEditor;
namespace MyTextEditor;

internal static class SupplementalSyntax
{
    private static readonly Regex code=new(@"(?<comment>//[^\r\n]*|\#[^\r\n]*|/\*[\s\S]*?\*/)|(?<str>""(?:\\.|[^""\\\r\n])*""|'(?:\\.|[^'\\\r\n])*')|(?<keyword>\b(?:if|else|elseif|while|for|foreach|function|def|class|return|import|from|try|catch|finally|throw|public|private|protected|static|new|let|var|const|struct|enum|switch|case|break|continue|async|await|using|echo|include|require|param|begin|process|end|in|not|and|or|true|false|null|None)\b)|(?<variable>\$[\w:]+)|(?<number>\b\d+(?:\.\d+)?\b)",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant,TimeSpan.FromMilliseconds(200));
    private static readonly Regex md=new(@"(?m)(?<keyword>^#{1,6}\s+.*$)|(?<str>`[^`\r\n]+`)|(?<variable>\*\*[^*\r\n]+\*\*|__[^_\r\n]+__)|(?<comment>^>.*$)",RegexOptions.CultureInvariant,TimeSpan.FromMilliseconds(150));
    public static void Apply(byte[] styles,Editor editor,bool dark)
    {
        if(styles.Length==0 || styles.Length!=editor.Length)return;
        editor.StartStyling(0,0);
        editor.SetStylingExFromBuffer(styles.Length,styles.AsBuffer());
        // Scintilla colors use BGR; styles 40–44 are reserved here for lightweight supplemental lexing.
        editor.StyleSetFore(40,dark?0x8ba66a:0x278000);
        editor.StyleSetFore(41,dark?0x78a5ce:0x1515a3);
        editor.StyleSetFore(42,dark?0xe8a6c5:0xa1008f);
        editor.StyleSetFore(43,dark?0xf4d49c:0xb05700);
        editor.StyleSetFore(44,dark?0xadd6b5:0x8a6a00);
    }

    public static byte[] Compute(string text,string language,CancellationToken token)
    {
        var styles=new byte[Encoding.UTF8.GetByteCount(text)];
        int previous=0;long offset=0;
        foreach(Match match in (language=="markdown"?md:code).Matches(text))
        {
            offset+=Encoding.UTF8.GetByteCount(text.AsSpan(previous,match.Index-previous));int length=Encoding.UTF8.GetByteCount(match.Value);
            token.ThrowIfCancellationRequested();
            styles.AsSpan((int)offset,length).Fill((byte)(match.Groups["comment"].Success?40:match.Groups["str"].Success?41:match.Groups["keyword"].Success?42:match.Groups["variable"].Success?43:44));
            offset+=length;previous=match.Index+match.Length;
        }
        return styles;
    }
}

internal static class MarkdownPreview
{
    public static StackPanel Render(string text)
    {
        var panel=new StackPanel{Spacing=8};
        bool code=false;var block=new StringBuilder();int lines=0;
        foreach(var line in text.Replace("\r\n","\n").Split('\n'))
        {
            if(++lines>3000){panel.Children.Add(new TextBlock{Text="Preview limited to the first 3,000 lines."});break;}
            if(line.TrimStart().StartsWith("```")){if(code){panel.Children.Add(new TextBlock{Text=block.ToString(),FontFamily=new FontFamily("Cascadia Mono"),FontSize=13,TextWrapping=TextWrapping.Wrap});block.Clear();}code=!code;continue;}
            if(code){block.AppendLine(line);continue;}if(string.IsNullOrWhiteSpace(line))continue;
            var item=new TextBlock{FontSize=15,TextWrapping=TextWrapping.Wrap};
            var heading=Regex.Match(line,@"^(#{1,6})\s+(.+)$");
            string value=line;
            if(heading.Success){item.FontSize=Math.Max(18,30-(heading.Groups[1].Length-1)*3);item.FontWeight=FontWeights.SemiBold;item.Margin=new Thickness(0,8,0,3);value=heading.Groups[2].Value;}
            else if(Regex.IsMatch(line,@"^\s*[-*+]\s+"))value=Regex.Replace(line,@"^\s*[-*+]\s+","• ");
            else if(line.StartsWith("> ")){item.Opacity=.8;item.Margin=new Thickness(12,0,0,0);value=line[2..];}
            else if(Regex.IsMatch(line,@"^\s*(---+|\*\*\*+)\s*$")){panel.Children.Add(new Border{Height=1,Opacity=.5,Background=new SolidColorBrush(Microsoft.UI.Colors.Gray)});continue;}
            Inline(item,value);panel.Children.Add(item);
        }
        if(block.Length>0)panel.Children.Add(new TextBlock{Text=block.ToString(),FontFamily=new FontFamily("Cascadia Mono"),TextWrapping=TextWrapping.Wrap});
        return panel;
    }
    private static void Inline(TextBlock text,string value)
    {
        int pos=0;
        foreach(Match match in Regex.Matches(value,@"\*\*([^*]+)\*\*|`([^`]+)`|\*([^*]+)\*|\[([^\]]+)\]\(([^)]+)\)"))
        {
            if(match.Index>pos)text.Inlines.Add(new Run{Text=value[pos..match.Index]});
            var run=new Run{Text=match.Groups[1].Success?match.Groups[1].Value:match.Groups[2].Success?match.Groups[2].Value:match.Groups[3].Success?match.Groups[3].Value:match.Groups[4].Value};
            if(match.Groups[1].Success)run.FontWeight=FontWeights.Bold;else if(match.Groups[2].Success)run.FontFamily=new FontFamily("Cascadia Mono");else if(match.Groups[3].Success)run.FontStyle=Windows.UI.Text.FontStyle.Italic;
            text.Inlines.Add(run);pos=match.Index+match.Length;
        }
        if(pos<value.Length)text.Inlines.Add(new Run{Text=value[pos..]});
    }
}

internal sealed class CompareWindow:Window
{
    public CompareWindow(string leftPath,string left,string rightPath,string right)
    {
        Title="Compare Files — MyTextEditor"; AppWindow.Resize(new Windows.Graphics.SizeInt32(1100,700));
        var grid=new Grid{ColumnSpacing=2};grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});grid.ColumnDefinitions.Add(new ColumnDefinition{Width=new GridLength(1,GridUnitType.Star)});
        grid.RowDefinitions.Add(new RowDefinition{Height=GridLength.Auto});grid.RowDefinitions.Add(new RowDefinition{Height=new GridLength(1,GridUnitType.Star)});
        var a=new EditorSurface();var b=new EditorSurface();var rows=Align(left,right);
        a.Initialize(string.Join("\n",rows.Select(r=>r.Left)),"plaintext");b.Initialize(string.Join("\n",rows.Select(r=>r.Right)),"plaintext");
        foreach(var surface in new[]{a,b}){surface.Engine.IndicSetStyle(9,IndicatorStyle.StraightBox);surface.Engine.IndicSetFore(9,0x46a5e5);surface.Engine.IndicSetUnder(9,true);surface.Engine.IndicatorCurrent=9;for(int i=0;i<rows.Count;i++)if(rows[i].Changed){long start=surface.Engine.PositionFromLine(i),end=surface.Engine.GetLineEndPosition(i);if(end>start)surface.Engine.IndicatorFillRange(start,end-start);}surface.Engine.ReadOnly=true;}
        var leftLabel=new TextBlock{Text=leftPath,TextTrimming=TextTrimming.CharacterEllipsis,Padding=new Thickness(10)};var rightLabel=new TextBlock{Text=rightPath,TextTrimming=TextTrimming.CharacterEllipsis,Padding=new Thickness(10)};
        Grid.SetColumn(rightLabel,1);Grid.SetColumn(b,1);Grid.SetRow(a,1);Grid.SetRow(b,1);grid.Children.Add(leftLabel);grid.Children.Add(rightLabel);grid.Children.Add(a);grid.Children.Add(b);Content=grid;
        bool syncing=false;a.Engine.UpdateUI+=(_,args)=>{if(syncing||(args.Updated&4)==0)return;syncing=true;try{b.Engine.FirstVisibleLine=a.Engine.FirstVisibleLine;}finally{syncing=false;}};b.Engine.UpdateUI+=(_,args)=>{if(syncing||(args.Updated&4)==0)return;syncing=true;try{a.Engine.FirstVisibleLine=b.Engine.FirstVisibleLine;}finally{syncing=false;}};
    }
    private sealed record Row(string Left,string Right,bool Changed);
    private static List<Row> Align(string left,string right)
    {
        var a=left.Replace("\r\n","\n").Split('\n');var b=right.Replace("\r\n","\n").Split('\n');var rows=new List<Row>();
        if((long)a.Length*b.Length>4_000_000){for(int n=0;n<Math.Max(a.Length,b.Length);n++){var x=n<a.Length?a[n]:"";var y=n<b.Length?b[n]:"";rows.Add(new(x,y,x!=y));}return rows;}
        var lengths=new int[a.Length+1,b.Length+1];for(int i=a.Length-1;i>=0;i--)for(int j=b.Length-1;j>=0;j--)lengths[i,j]=a[i]==b[j]?lengths[i+1,j+1]+1:Math.Max(lengths[i+1,j],lengths[i,j+1]);
        int p=0,q=0;while(p<a.Length||q<b.Length){if(p<a.Length&&q<b.Length&&a[p]==b[q]){rows.Add(new(a[p++],b[q++],false));}
            else if(p<a.Length&&q<b.Length&&lengths[p+1,q]==lengths[p,q+1])rows.Add(new(a[p++],b[q++],true));
            else if(q==b.Length||p<a.Length&&lengths[p+1,q]>=lengths[p,q+1])rows.Add(new(a[p++],"",true));else rows.Add(new("",b[q++],true));}return rows;
    }
}

