using Syncfusion.DocIO.DLS;
using Syncfusion.DocToPDFConverter;
using Syncfusion.Pdf;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Convert.Document
{
	public class WordToPDF : IDocumentConvert
	{
		public Stream ConvertToPDf(string fullPath)
		{
			using (var fs = new FileStream(fullPath, FileMode.Open))
			{

				using (WordDocument wordDocument = new WordDocument(fs, Syncfusion.DocIO.FormatType.Docx))
				{
					using (DocToPDFConverter converter = new DocToPDFConverter())
					{
						//Converts Word document into PDF document
						using (var pdfDocument = converter.ConvertToPDF(wordDocument))
						{
							var fileStream = new MemoryStream();
							//Saves the PDF document
							pdfDocument.Save(fileStream);
							fileStream.Flush();
							fileStream.Seek(0, SeekOrigin.Begin);
							return fileStream;
						}
					};
				}

			}
		}

	}
}
