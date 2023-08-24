using Syncfusion.Pdf;
using Syncfusion.Presentation;
using Syncfusion.PresentationToPdfConverter;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Convert.Document
{
	public class PptToPDF : IDocumentConvert
	{
		public Stream ConvertToPDf(string fullPath)
		{
			using (var fs = new FileStream(fullPath, FileMode.Open))
			{
				//Open the existing PowerPoint presentation with loaded stream.
				using (IPresentation pptxDoc = Presentation.Open(fs))
				{

					//Convert the PowerPoint document to PDF document.
					using (var pdfDocument = PresentationToPdfConverter.Convert(pptxDoc))
					{
						var fileStream = new MemoryStream();
						//Save the converted PDF document to MemoryStream.
						pdfDocument.Save(fileStream);
						fileStream.Flush();
						fileStream.Seek(0, SeekOrigin.Begin);
						return fileStream;
					}
				}
			}
		}
	}

}
