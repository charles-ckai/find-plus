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

		private ConcurrentDictionary<string, TextPosition> postions = new ConcurrentDictionary<string, TextPosition>();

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
								foreach (var match in docMatchs)
								{
									var startTextPosition = richTextBoxAdv.Document.GetTextPosition(match.StartTextPositionStr);
									if (startTextPosition == null) return;
									var endTextPosition = richTextBoxAdv.Document.GetTextPosition(match.EndTextPositionStr);
									if (endTextPosition == null) return;
									startTextPosition.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
									startTextPosition.Paragraph.CharacterFormat.FontColor = Colors.Red;
									endTextPosition.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
									endTextPosition.Paragraph.CharacterFormat.FontColor = Colors.Red;
									postions.TryAdd(match.StartTextPositionStr, startTextPosition);
									postions.TryAdd(match.EndTextPositionStr, endTextPosition);
									richTextBoxAdv.Selection.SelectionRanges.Add(startTextPosition, endTextPosition);
									
								}

							});

							break;
						}
					}
					catch (Exception e)
					{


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
								if (postions.ContainsKey(docMatch.StartTextPositionStr))
									postions[docMatch.StartTextPositionStr]?.MoveToLineStart();
								else
								{
									richTextBoxAdv.Dispatcher.Invoke(() => {

										var startTextPosition = richTextBoxAdv.Document.GetTextPosition(docMatch.StartTextPositionStr);
										if (startTextPosition == null) return;
										var endTextPosition = richTextBoxAdv.Document.GetTextPosition(docMatch.EndTextPositionStr);
										if (endTextPosition == null) return;
										startTextPosition.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
										startTextPosition.Paragraph.CharacterFormat.FontColor = Colors.Red;
										endTextPosition.Paragraph.CharacterFormat.HighlightColor = HighlightColor.Yellow;
										endTextPosition.Paragraph.CharacterFormat.FontColor = Colors.Red;
										postions.TryAdd(docMatch.StartTextPositionStr, startTextPosition);
										postions.TryAdd(docMatch.EndTextPositionStr, endTextPosition);
										richTextBoxAdv.Selection.SelectionRanges.Add(startTextPosition, endTextPosition);
										startTextPosition.MoveToLineStart();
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
