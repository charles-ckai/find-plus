

namespace find_plus
{
    public class ApplicationContext 
    {
        private string currentDirectoryPath;

        /// <summary>
        /// 当前文件夹路径
        /// </summary>
        public string CurrentDirectoyPath
        {
            get { return currentDirectoryPath; }
            set
            {
                currentDirectoryPath = value;
            }
        }

    }
}
