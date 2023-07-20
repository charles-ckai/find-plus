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
using static System.Net.WebRequestMethods;
using File = System.IO.File;

namespace find_plus.Views.ContentViews.Contents;

public partial class TextView : UserControl
{
	private readonly TextEditor _textEditor;
	private RegistryOptions _registryOptions;
	private readonly TextMate.Installation _textMateInstallation;

	private ThemeName _currentTheme;

	private string currentFilePath;
	public TextView(string currentFilePath)
    {
        InitializeComponent();
		_textEditor = this.FindControl<TextEditor>("Editor");
		_textEditor.HorizontalScrollBarVisibility = Avalonia.Controls.Primitives.ScrollBarVisibility.Visible;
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

		if (Application.Current.ActualThemeVariant.InheritVariant == ThemeVariant.Dark)
		{
			_currentTheme = ThemeName.DarkPlus;
		}
		else
		{
			_currentTheme = ThemeName.LightPlus;
		}
		_registryOptions = new RegistryOptions(_currentTheme);
		_textMateInstallation = _textEditor.InstallTextMate(_registryOptions);

		if (!File.Exists(currentFilePath))
		{
			_textEditor.Document = new  AvaloniaEdit.Document.TextDocument(find_plus.Assets.Localization.Resources.File_is_not_exists);

			return;
		}
		_textEditor.Document = new AvaloniaEdit.Document.TextDocument(File.ReadAllText(currentFilePath));

		Language language = _registryOptions.GetLanguageByExtension(Path.GetExtension(currentFilePath));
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