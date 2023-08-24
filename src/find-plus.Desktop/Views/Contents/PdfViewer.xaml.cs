using find_plus.Common.Models;
using find_plus.Common.Search;
using find_plus.Desktop.ViewModels;
using Syncfusion.Drawing;
using Syncfusion.Pdf.Graphics;
using Syncfusion.Windows.PdfViewer;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using System.Windows.Controls;
using System.Windows.Media;

namespace find_plus.Desktop.Views.Contents
{
	/// <summary>
	/// PdfViewer.xaml 的交互逻辑
	/// </summary>
	public partial class PdfViewer : BaseContentView, IDisposable
	{

		private PdfViewInfo _pdfViewInfo;
		public PdfViewer(PdfViewInfo pdfViewInfo)
		{

			_pdfViewInfo = pdfViewInfo;


			InitializeComponent();
			
			DataContext = new PdfViewerViewModel(pdfViewInfo);
			pdfviewer.ToolbarSettings.ShowFileTools = false;
			pdfviewer.ToolbarSettings.ShowAnnotationTools = false;

			

#if !DEBUG
pdfviewer1.EnableNotificationBar = false;
#endif
		}



		//protected override void OnInitialized(EventArgs e)
		//{
		//    base.OnInitialized(e);
		//    this.Dispatcher.Invoke(new Action(() => { pdfviewer1.Load(_pdfViewInfo.Path); }));


		//}

		public void Dispose()
		{
			pdfviewer.Unload(true);

			pdfviewer = null;
			if (this.DataContext is PdfViewerViewModel pdfViewerViewModel)
			{

				pdfViewerViewModel.FilePath.Close();

				this.DataContext = null;
			}

			// Suppress finalization.
			GC.SuppressFinalize(this);
		}

		public override void GoToLine(SearchMatch match)
		{
		}

		public override void GoToPage(SearchMatch match)
		{
			pdfviewer.GotoPage(match.PageNumber);
		}
	}
}
