using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Desktop.Models;
using Syncfusion.Pdf.Parsing;
using Syncfusion.Pdf;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;

namespace find_plus.Desktop.ViewModels
{
    public class PdfViewerViewModel : ObservableRecipient
    {
        private Stream filePath;

        public Stream FilePath
        {
            get { return filePath; }
            set { filePath = value; OnPropertyChanged(nameof(FilePath)); }
        }

        public PdfViewInfo InitFile { get; set; }
        public PdfViewerViewModel(PdfViewInfo initFile)
        {
            try
			{
                //Create a new instance for the PDF analyzer.
				PdfDocumentAnalyzer analyzer = new PdfDocumentAnalyzer(initFile.Path);

				//Get the syntax errors.
				SyntaxAnalyzerResult result = analyzer.AnalyzeSyntax();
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
					MessageBox.Show(builder.ToString(), "Result");
                    return;
				}
				
				InitFile = initFile;
                var stream = new MemoryStream();
                using (var fs = new FileStream(initFile.Path, FileMode.Open))
                {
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
