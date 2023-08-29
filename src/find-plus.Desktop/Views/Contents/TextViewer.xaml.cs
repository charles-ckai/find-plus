using find_plus.Common;
using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Desktop.ViewModels.Contents;
using ICSharpCode.AvalonEdit;
using Syncfusion.Data.Extensions;
using System;
using System.Collections.Generic;
using System.ComponentModel.Design;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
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
	/// TextViewer.xaml 的交互逻辑
	/// </summary>
	public partial class TextViewer : BaseContentView
	{
		private TextViewerViewModel vm;

		private Dictionary<string, ITextMarker> marks = new Dictionary<string, ITextMarker>();
		public TextViewer(TextViewInfo textViewInfo)
		{
			InitializeComponent();
			vm = new TextViewerViewModel(textViewInfo);
			DataContext = vm;
			InitializeTextMarkerService();

			if (textViewInfo.Matchs != null && textViewInfo.Matchs.Count > 0)
			{
				foreach (var match in textViewInfo.Matchs)
				{
					if(match is SearchTextMatch textMatch)
						AddSearchMark(textMatch);
				}
			}

		}

		private void AddSearchMark(SearchTextMatch match)
		{
			ITextMarker marker = textMarkerService.Create(match.MatchString, match.LineNumber, match.WordIndex);
			marker.MarkerTypes = TextMarkerTypes.ScrollBarRightTriangle;
			marker.MarkerColor = Colors.Yellow;
			marker.BackgroundColor = Colors.RosyBrown;
			marks.Add(match.MatchString + match.LineNumber + match.WordIndex, marker);
		}

		ITextMarkerService textMarkerService;

		void InitializeTextMarkerService()
		{
			var textMarkerService = new TextMarkerService(vm.DocumentRoot.Document);
			avEditor.TextArea.TextView.BackgroundRenderers.Add(textMarkerService);
			avEditor.TextArea.TextView.LineTransformers.Add(textMarkerService);
			this.textMarkerService = textMarkerService;
		}

		void RemoveAllClick(object sender, RoutedEventArgs e)
		{
			textMarkerService.RemoveAll(m => true);
		}

		void RemoveSelectedClick(object sender, RoutedEventArgs e)
		{
			textMarkerService.RemoveAll(IsSelected);
		}

		void AddMarkerFromSelectionClick(object sender, RoutedEventArgs e)
		{
			ITextMarker marker = textMarkerService.Create(avEditor.SelectionStart, avEditor.SelectionLength);
			marker.MarkerTypes = TextMarkerTypes.SquigglyUnderline;
			marker.MarkerColor = Colors.Red;
		}

		bool IsSelected(ITextMarker marker)
		{
			int selectionEndOffset = avEditor.SelectionStart + avEditor.SelectionLength;
			if (marker.StartOffset >= avEditor.SelectionStart && marker.StartOffset <= selectionEndOffset)
				return true;
			if (marker.EndOffset >= avEditor.SelectionStart && marker.EndOffset <= selectionEndOffset)
				return true;
			return false;
		}
		public override void GoTo(SearchMatchBase textMatch)
		{
			if (textMatch is SearchTextMatch match)
			{
				var key = match.MatchString + match.LineNumber + match.WordIndex;
				if (!marks.ContainsKey(key))
				{
					AddSearchMark(match);
				}
				else
				{
					marks[key].BackgroundColor = Colors.LightSlateGray;
					marks.ForEach(mark =>
					{
						if (mark.Key != key)
						{
							mark.Value.BackgroundColor = Colors.RosyBrown;
						}
					});
				}
				if (avEditor.IsLoaded)
					avEditor.ScrollToLine(match.LineNumber);
				avEditor.Loaded += (sender, s) =>
				{
					avEditor.ScrollToLine(match.LineNumber);
				};
			}

		}



	
	}
}
