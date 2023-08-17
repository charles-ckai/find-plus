using find_plus.Common;
using find_plus.Common.Models;
using find_plus.Desktop.ViewModels.Contents;
using ICSharpCode.AvalonEdit;
using System;
using System.Collections.Generic;
using System.ComponentModel.Design;
using System.Linq;
using System.Text;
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
		public TextViewer(TextViewInfo textViewInfo)
		{
			InitializeComponent();
			vm = new TextViewerViewModel(textViewInfo);
			DataContext = vm;
			InitializeTextMarkerService();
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
		public override void GoToLine(int number)
		{
		
			avEditor.ScrollToLine(number);
		}

		public override void GoToPage(int page)
		{
		}
	}
}
