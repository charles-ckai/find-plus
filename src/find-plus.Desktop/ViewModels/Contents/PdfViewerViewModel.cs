
using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Common.Models;
using Syncfusion.Pdf;
using Syncfusion.Pdf.Parsing;
using System;
using System.IO;
using System.Text;
using Pdf= Syncfusion.Pdf.Parsing;
namespace find_plus.Desktop.ViewModels
{
	public partial class PdfViewerViewModel : ObservableRecipient
    {
        private Stream filePath;

        public Stream FilePath
        {
            get { return filePath; }
            set { filePath = value; OnPropertyChanged(nameof(FilePath)); }
        }

        [ObservableProperty]
        private string message;

        public PdfViewInfo InitFile { get; set; }
        public PdfViewerViewModel(PdfViewInfo initFile)
        {
            try
			{
                //Create a new instance for the PDF analyzer.
			
				
				InitFile = initFile;
                var stream = new MemoryStream();
                using (var fs = new FileStream(initFile.Path, FileMode.Open))
                {
					var analyzer = new PdfDocumentAnalyzer(fs);

                    //Get the syntax errors.
                    var result = analyzer.AnalyzeSyntax();
                    analyzer.Close();
                    //Check whether the document is corrupted or not.
                    if (result.IsCorrupted)
                    {
                        StringBuilder builder = new StringBuilder();
                        builder.AppendLine(Resources.Localization.Resources.The_PDF_document_is_corrupted_);
                        int count = 1;
                        foreach (PdfException exception in result.Errors)
                        {
                            builder.AppendLine(count++.ToString() + ": " + exception.Message);
                        }
                        Message = builder.ToString();
                        return;
                    }
                    fs.CopyTo(stream);
                    stream.Flush();
                    stream.Seek(0, SeekOrigin.Begin);
                }
                FilePath = stream;
            }
            catch (Exception e)
            {

                throw;
            }

         
        }
    }
}
