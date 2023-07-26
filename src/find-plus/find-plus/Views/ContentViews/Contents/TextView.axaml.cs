using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Styling;
using AvaloniaEdit;
using AvaloniaEdit.Folding;
using AvaloniaEdit.TextMate;
using System.Collections.Generic;
using System.IO;
using TextMateSharp.Grammars;
using Brushes = Avalonia.Media.Brushes;
using File = System.IO.File;

namespace find_plus.Views.ContentViews.Contents;

public partial class TextView : UserControl
{
    private readonly TextEditor _textEditor;
    private RegistryOptions _registryOptions;
    private readonly TextMate.Installation _textMateInstallation;

    private ThemeName _currentTheme;

#pragma warning disable CS0169 // 从不使用字段“TextView.currentFilePath”
    private string currentFilePath;
#pragma warning restore CS0169 // 从不使用字段“TextView.currentFilePath”
#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
    public TextView(string currentFilePath)
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
    {
        AvaloniaXamlLoader.Load(this);

#pragma warning disable CS8601 // 引用类型赋值可能为 null。
        _textEditor = this.FindControl<TextEditor>("Editor");
#pragma warning restore CS8601 // 引用类型赋值可能为 null。
#pragma warning disable CS8602 // 解引用可能出现空引用。
        _textEditor.HorizontalScrollBarVisibility = Avalonia.Controls.Primitives.ScrollBarVisibility.Visible;
#pragma warning restore CS8602 // 解引用可能出现空引用。
        _textEditor.ShowLineNumbers = true;
        _textEditor.Options.ShowBoxForControlCharacters = true;
        _textEditor.TextArea.RightClickMovesCaret = true;

        _textEditor.Background = Brushes.Transparent;
        _textEditor.IsReadOnly = true;
        _textEditor.ContextMenu = new ContextMenu
        {
            ItemsSource = new List<MenuItem>
                {
                    new MenuItem { Header = find_plus.Assets.Localization.Resources.Copy, InputGesture = new KeyGesture(Key.C, KeyModifiers.Control) },
                }
        };

#pragma warning disable CS8602 // 解引用可能出现空引用。
        if (Application.Current.ActualThemeVariant.InheritVariant == ThemeVariant.Dark)
        {
            _currentTheme = ThemeName.DarkPlus;
        }
        else
        {
            _currentTheme = ThemeName.LightPlus;
        }
#pragma warning restore CS8602 // 解引用可能出现空引用。
        _registryOptions = new RegistryOptions(_currentTheme);
        _textMateInstallation = _textEditor.InstallTextMate(_registryOptions);

        if (!File.Exists(currentFilePath))
        {
            _textEditor.Document = new AvaloniaEdit.Document.TextDocument(find_plus.Assets.Localization.Resources.File_is_not_exists);

            return;
        }
        _textEditor.Document = new AvaloniaEdit.Document.TextDocument(File.ReadAllText(currentFilePath));

        Language language = _registryOptions.GetLanguageByExtension(Path.GetExtension(currentFilePath));
        if (language != null)
        {
            _textMateInstallation.SetGrammar(_registryOptions.GetScopeByLanguageId(language.Id));
            if (language.Id == "xml")
            {
                var _foldingManager = FoldingManager.Install(_textEditor.TextArea);

                var strategy = new XmlFoldingStrategy();
                strategy.UpdateFoldings(_foldingManager, _textEditor.Document);
                return;
            }
        }

    }
}