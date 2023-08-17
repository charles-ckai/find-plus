using find_plus.Common.Models;
using find_plus.Desktop.ViewModels;
using System;
using System.Windows.Controls;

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
            pdfviewer1.ToolbarSettings.ShowFileTools = false;
            pdfviewer1.ToolbarSettings.ShowAnnotationTools = false;
			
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
            pdfviewer1.Unload(true);
            pdfviewer1 = null;
            if (this.DataContext is PdfViewerViewModel pdfViewerViewModel)
            {

                pdfViewerViewModel.FilePath.Dispose();

                this.DataContext = null;
            }
          
            // Suppress finalization.
            GC.SuppressFinalize(this);
        }

		public override void GoToLine(int number)
		{
		}

		public override void GoToPage(int page)
		{
			pdfviewer1.GotoPage(page);
		}
	}
}
