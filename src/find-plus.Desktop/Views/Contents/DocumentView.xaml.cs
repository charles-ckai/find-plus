using find_plus.Common.Models;
using find_plus.Common.Search;
using ICSharpCode.AvalonEdit.Editing;
using Syncfusion.DocIO.DLS;
using Syncfusion.Windows.Controls.RichTextBoxAdv;
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Navigation;
using System.Windows.Shapes;

namespace find_plus.Desktop.Views.Contents
{
	/// <summary>
	/// DocumentView.xaml 的交互逻辑
	/// </summary>
	public partial class DocumentView : BaseContentView
	{

		private Task task;

		private ConcurrentDictionary<int, (TextPosition, TextPosition)> postions = new ConcurrentDictionary<int, (TextPosition, TextPosition)>();

		public DocumentView(TextViewInfo textViewInfo)
		{
			InitializeComponent();
			task = richTextBoxAdv.LoadAsync(textViewInfo.Path);

			Task.Run(() =>
			{
				while (true)
				{
					try
					{

						if (task.IsCompleted)
						{

							loading.Dispatcher.Invoke(() => { loading.Visibility = Visibility.Collapsed; });
							var docMatchs = textViewInfo.Matchs.OfType<SearchDocMatch>();
							richTextBoxAdv.Dispatcher.Invoke(() =>
							{
								if (textViewInfo.SearchParameter == null) return;
								FindOptions findOptions = FindOptions.None;
								if (textViewInfo.SearchParameter.MatchCase)
								{
									if (textViewInfo.SearchParameter.MatchWholeWord)
										findOptions = FindOptions.CaseSensitiveWholeWord;
									else
										findOptions = FindOptions.CaseSensitive;
								}
								var searchResults = richTextBoxAdv.FindAll(textViewInfo.SearchParameter.Keywords, findOptions);

								if (searchResults == null) return;

								for (int i = 0; i < searchResults.Count; i++)
								{
									//searchResults[i].Start.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
									//searchResults[i].Start.Paragraph.CharacterFormat.FontColor = Colors.Red;
									//searchResults[i].End.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
									//searchResults[i].End.Paragraph.CharacterFormat.FontColor = Colors.Red;
									richTextBoxAdv.Selection.CharacterFormat.HighlightColor=HighlightColor.Yellow;
									richTextBoxAdv.Selection.CharacterFormat.FontColor = Colors.Red;
									richTextBoxAdv.Selection.SelectionRanges.Add(searchResults[i].Start, searchResults[i].End);
									postions.TryAdd(i, (searchResults[i].Start, searchResults[i].End));
								}


								

							});

							break;
						}
					}
					catch (Exception e)
					{
						break;

					}
				}

			});

		}

		public override void GoTo(SearchMatchBase match)
		{
			base.GoTo(match);

			Task.Run(() =>
			{
				while (true)
				{
					try
					{
						if (task.IsCompleted)
						{
							if (match is SearchDocMatch docMatch)
							{
								if (postions.ContainsKey(docMatch.IndexInSearch))
								{
									richTextBoxAdv.Dispatcher.Invoke(() =>
									{
										postions[docMatch.IndexInSearch].Item1.MoveToParagraphStart();
									});
									
								}

							}
							break;
						}
					}
					catch (Exception e)
					{
						break;

					}
				}
			});

		}

		private void RichTextBoxAdv_ApplyTemplateEvent(object? sender, EventArgs e)
		{
			if (richTextBoxAdv.VerticalScrollBar != null)
			{
				richTextBoxAdv.VerticalScrollBar.ValueChanged += (sender, e) =>
				{
					var now = richTextBoxAdv.VerticalScrollBar.Value;
				};

				richTextBoxAdv.VerticalScrollBar.Loaded += (sender, e) =>
				{

					//Task.Run(() => {


					//	Task.Delay(300).Wait();
					//	App.Current.Dispatcher.Invoke(() => {

					//		richTextBoxAdv.VerticalScrollBar.Value = 5500;

					//	});
					//});

				};



			}


		}
	}
}
